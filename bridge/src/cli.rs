pub const HELP: &str = "\
Usage: ymirror [options]

  --listen <url>   RTMP address to wait for OBS on (rtmp://0.0.0.0:1935/live/goggles)
  --senders <addr> Address to wait for sender apps on (0.0.0.0:9735)
  --input <url>    Take the video from any ffmpeg input instead of waiting for OBS.
                   A file plays in real time, over and over unless --once
  --port <path>    The goggles' serial port (/dev/ttyGS0). A regular file gets
                   the session written to it instead, for a dry run
  --fps <n>        The source's frame rate (60)
  --once           Exit when the source disconnects
  --trace          Log every frame from the goggles that differs from the
                   last of its kind
  --help           Show this

In OBS: server rtmp://<this pi>:1935/live, stream key goggles.
What the encoder has to produce is in docs/GOGGLES_PROTOCOL.md, section 6.";

const LISTEN: &str = "rtmp://0.0.0.0:1935/live/goggles";
const SENDERS: &str = "0.0.0.0:9735";
const PORT: &str = "/dev/ttyGS0";

#[derive(Debug, PartialEq)]
pub struct Options {
    pub listen: String,
    pub senders: String,
    /// Replaces listening when set
    pub input: Option<String>,
    pub port: String,
    pub fps: f64,
    pub once: bool,
    pub trace: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            listen: LISTEN.into(),
            senders: SENDERS.into(),
            input: None,
            port: PORT.into(),
            fps: 60.0,
            once: false,
            trace: false,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Command {
    Run(Options),
    Help,
}

impl Command {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Options::default();
        let mut args = args.iter().map(String::as_str);
        while let Some(flag) = args.next() {
            let mut value = || {
                args.next()
                    .map(String::from)
                    .ok_or(format!("'{flag}' needs a value"))
            };
            match flag {
                "--help" | "-h" | "help" => return Ok(Self::Help),
                "--once" => options.once = true,
                "--trace" => options.trace = true,
                "--listen" => options.listen = value()?,
                "--senders" => options.senders = value()?,
                "--input" => options.input = Some(value()?),
                "--port" => options.port = value()?,
                "--fps" => {
                    let fps = value()?;
                    options.fps = match fps.parse() {
                        Ok(n) if n > 0.0 => n,
                        _ => return Err(format!("'{fps}' isn't a frame rate")),
                    };
                }
                _ => return Err(format!("Unknown option '{flag}'")),
            }
        }
        Ok(Self::Run(options))
    }
}

pub fn usage_error(message: &str) -> i32 {
    eprintln!("{message}\n\n{HELP}");
    2
}

#[cfg(test)]
#[path = "cli.test.rs"]
mod tests;
