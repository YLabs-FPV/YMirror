mod cli;
mod h264;
mod input;
mod output;
mod relay;

use std::sync::atomic::{AtomicBool, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);

/// Set by the first Ctrl+C. The relay finishes the packet it is writing
/// before it looks: half a packet leaves the goggles waiting for the rest
pub fn stopping() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// A second Ctrl+C doesn't wait for anything
extern "C" fn on_signal(_signal: libc::c_int) {
    if STOP.swap(true, Ordering::SeqCst) {
        unsafe { libc::_exit(130) }
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match cli::Command::parse(&args) {
        Ok(cli::Command::Run(options)) => options,
        Ok(cli::Command::Help) => {
            println!("{}", cli::HELP);
            return Ok(());
        }
        Err(message) => std::process::exit(cli::usage_error(&message)),
    };

    let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGINT, handler);
        libc::signal(libc::SIGTERM, handler);
    }
    relay::run(&options)
}
