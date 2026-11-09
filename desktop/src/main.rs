//! The command line: arguments in, the library's events printed. Everything
//! that does real work is in the library, so the Tauri app can be a second
//! front end on the same code. This front end only parses, prints, and waits.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;

use anyhow::{Result, bail};

use ymirror_send::{Encoder, Event, Level, RateControl, Settings, State, run};

const HELP: &str = "\
Usage: ymirror-send [options]

  --display <n>        which screen (0, the primary one)
  --encoder <name>     auto, x264, nvenc, qsv, videotoolbox (auto)
  --bitrate <mbps>     (6)
  --rate-control <rc>  cbr, vbr (cbr)
  --fps <n>            (60)
  --max-picture <kb>   drop pictures bigger than this (56)
  --play <file.flv>    replay a prepared FLV file instead of capturing a screen
  --list               show the displays and the encoders that are available
  --help               show this

Captures the screen with ffmpeg and sends it to DJI goggles plugged into this
computer. ffmpeg must be on the PATH. --play is for testing without a screen or
an encoder.

Plug the goggles into a USB-A port with an A-to-C cable and open More > DJI
Virtual Flight on them. Windows needs DJI's USB driver, which DJI Assistant 2
installs; close DJI Assistant itself while sending.";

struct Args {
    display: u32,
    encoder: Encoder,
    bitrate_mbps: f64,
    rate_control: RateControl,
    fps: u16,
    max_picture_kb: usize,
    play: Option<PathBuf>,
    list: bool,
    help: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            display: 0,
            encoder: Encoder::Auto,
            bitrate_mbps: 6.0,
            rate_control: RateControl::Cbr,
            fps: 60,
            max_picture_kb: ymirror_send::goggles::MAX_PICTURE / 1000,
            play: None,
            list: false,
            help: false,
        }
    }
}

fn main() -> Result<()> {
    let args = match parse(std::env::args().skip(1).collect()) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}\n\n{HELP}");
            std::process::exit(2);
        }
    };
    if args.help {
        println!("{HELP}");
        return Ok(());
    }
    if args.list {
        println!("encoders (probed on this machine):");
        for (name, opens) in ymirror_send::encoders() {
            println!(
                "  {name:<14} {}",
                if opens { "available" } else { "not available" }
            );
        }
        if cfg!(target_os = "macos") {
            println!(
                "\ndisplays: pass --display <n>, the n of \"Capture screen n\" in\n  \
                 ffmpeg -f avfoundation -list_devices true -i \"\""
            );
        } else {
            println!("\ndisplays: pass --display <n>, the ddagrab output index (0 is primary)");
        }
        return Ok(());
    }

    let settings = Settings {
        fps: args.fps,
        bitrate_bps: (args.bitrate_mbps * 1_000_000.0) as u32,
        rate_control: args.rate_control,
        encoder: args.encoder,
        display: args.display,
        play: args.play,
        max_picture: args.max_picture_kb * 1000,
    };

    // Ctrl+C sets the flag; the run loop sees it, ends, and dropping the
    // backend kills the ffmpeg child.
    let stop = Arc::new(AtomicBool::new(false));
    ctrlc::set_handler({
        let stop = Arc::clone(&stop);
        move || stop.store(true, Ordering::SeqCst)
    })
    .ok();

    // The library blocks while it runs, reporting through the channel; this
    // thread does the printing.
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || run(settings, tx, stop));

    for event in rx {
        print_event(&event);
    }
    worker
        .join()
        .unwrap_or_else(|_| bail!("the sender thread panicked"))
}

fn print_event(event: &Event) {
    match event {
        Event::Connecting => println!("[goggles] looking for them on USB"),
        Event::Unreachable(reason) => println!("[goggles] {reason}"),
        Event::Connected => println!("[goggles] connected"),
        Event::Identified => println!("[goggles] answered"),
        Event::Disconnected => println!("[goggles] disconnected"),
        Event::Status { state, shown } => {
            println!("[goggles] {}: {shown} shown", state_text(*state))
        }
        Event::Notice { level, text } => println!("[goggles] {}: {text}", level_text(*level)),
        Event::Dropped => println!("[video] dropped a picture"),
        Event::Backend(message) => println!("[video] {message}"),
        Event::Ended => println!("[video] the source ended"),
    }
}

fn state_text(state: State) -> &'static str {
    match state {
        State::Waiting => "waiting for DJI Virtual Flight",
        State::Showing => "showing",
    }
}

fn level_text(level: Level) -> &'static str {
    match level {
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Fatal => "fatal",
    }
}

fn parse(args: Vec<String>) -> Result<Args> {
    let mut out = Args::default();
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| anyhow::anyhow!("'{flag}' needs a value"))
        };
        match flag.as_str() {
            "--help" | "-h" | "help" => out.help = true,
            "--list" => out.list = true,
            "--play" => out.play = Some(PathBuf::from(value()?)),
            "--display" => out.display = parse_num(&value()?, "display")?,
            "--fps" => out.fps = parse_num(&value()?, "fps")?,
            "--max-picture" => out.max_picture_kb = parse_num(&value()?, "max-picture")?,
            "--bitrate" => {
                let text = value()?;
                out.bitrate_mbps = match text.parse() {
                    Ok(n) if n > 0.0 => n,
                    _ => bail!("'{text}' isn't a bitrate in Mbps"),
                };
            }
            "--encoder" => {
                let name = value()?;
                out.encoder = match name.as_str() {
                    "auto" => Encoder::Auto,
                    "x264" => Encoder::X264,
                    "nvenc" => Encoder::Nvenc,
                    "qsv" => Encoder::Qsv,
                    "videotoolbox" => Encoder::VideoToolbox,
                    _ => bail!("unknown encoder '{name}'"),
                };
            }
            "--rate-control" => {
                let name = value()?;
                out.rate_control = match name.as_str() {
                    "cbr" => RateControl::Cbr,
                    "vbr" => RateControl::Vbr,
                    _ => bail!("unknown rate control '{name}' (cbr or vbr)"),
                };
            }
            _ => bail!("unknown option '{flag}'"),
        }
    }
    Ok(out)
}

fn parse_num<T: std::str::FromStr>(text: &str, what: &str) -> Result<T> {
    text.parse()
        .map_err(|_| anyhow::anyhow!("'{text}' isn't a {what}"))
}
