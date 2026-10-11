use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::os::unix::io::AsRawFd;
use std::time::{Duration, Instant};

/// The gadget's serial port hands back short writes above this
const WRITE_CHUNK: usize = 16384;
const SLOW_WRITE: Duration = Duration::from_millis(100);

/// The serial port the goggles are on, or a file standing in for it
pub struct Link {
    file: File,
    live: bool,
}

impl Link {
    pub fn open(path: &str) -> io::Result<Self> {
        let live = std::fs::metadata(path).is_ok_and(|m| m.file_type().is_char_device());
        if !live {
            println!("[goggles] {path} isn't a serial port, writing the session to it instead");
            let file = File::create(path)?;
            return Ok(Self { file, live });
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY)
            .open(path)?;
        raw_mode(&file);
        Ok(Self { file, live })
    }

    /// Whether there are goggles on it to answer
    pub fn is_live(&self) -> bool {
        self.live
    }

    /// The goggles' side to read from, when there are goggles
    pub fn reader(&self) -> io::Result<Option<File>> {
        if !self.live {
            return Ok(None);
        }
        self.file.try_clone().map(Some)
    }

    pub fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        let started = Instant::now();
        for chunk in bytes.chunks(WRITE_CHUNK) {
            self.file.write_all(chunk)?;
        }
        let took = started.elapsed();
        if took > SLOW_WRITE {
            eprintln!(
                "[goggles] {} bytes took {} ms to send, the goggles aren't keeping up",
                bytes.len(),
                took.as_millis()
            );
        }
        Ok(())
    }
}

/// Without this the tty layer would rewrite bytes and echo them back
fn raw_mode(file: &File) {
    let fd = file.as_raw_fd();
    unsafe {
        let mut tio: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut tio) != 0 {
            eprintln!("[goggles] can't read the port's settings");
            return;
        }
        libc::cfmakeraw(&mut tio);
        libc::tcsetattr(fd, libc::TCSAFLUSH, &tio);
    }
}
