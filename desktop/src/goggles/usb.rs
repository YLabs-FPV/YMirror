//! On a USB-A port the goggles are a device (2ca3:0020) with a DUML interface.
//! Windows can only reach it through the driver DJI Assistant 2 installs

#[cfg(not(windows))]
mod nusb;
#[cfg(windows)]
mod windows;

use std::io;
use std::time::Duration;

pub const VENDOR: u16 = 0x2CA3;
pub const PRODUCT: u16 = 0x0020;
pub const INTERFACE: u8 = 4;
pub const CLASS: (u8, u8, u8) = (0xFF, 0x43, 0x01);
pub const OUT: u8 = 0x04;
pub const IN: u8 = 0x85;
const WRITE_SIZE: usize = 16 * 1024;
const WRITE_TIMEOUT: Duration = Duration::from_millis(500);

pub trait Transport: Send + Sync {
    /// Empty when nothing arrived in time
    fn read(&self, timeout: Duration) -> io::Result<Vec<u8>>;

    fn write(&self, data: &[u8]) -> io::Result<()>;
}

#[derive(Debug)]
pub enum OpenError {
    NotFound,
    Failed(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str(NOT_FOUND),
            Self::Failed(why) => f.write_str(why),
        }
    }
}

const NOT_FOUND: &str = "no goggles on USB: plug them into a USB-A port with an A-to-C cable";
pub const FULL_SPEED: &str = "the goggles are on a full-speed (12 Mbps) USB link, too slow \
for video: try another cable or port";

pub fn open() -> Result<Box<dyn Transport>, OpenError> {
    #[cfg(windows)]
    return windows::open();
    #[cfg(not(windows))]
    return nusb::open();
}
