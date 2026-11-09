use std::io;
use std::sync::Mutex;
use std::time::Duration;

use nusb::MaybeFuture;
use nusb::transfer::{Bulk, Completion, In, Out, TransferError};
use nusb::{Endpoint, Speed};

use super::{
    CLASS, FULL_SPEED, IN, INTERFACE, OUT, OpenError, PRODUCT, Transport, VENDOR, WRITE_SIZE,
    WRITE_TIMEOUT,
};

const READS_QUEUED: usize = 4;
const READ_SIZE: usize = 16 * 1024;

struct Nusb {
    reader: Mutex<Endpoint<Bulk, In>>,
    writer: Mutex<Endpoint<Bulk, Out>>,
}

pub fn open() -> Result<Box<dyn Transport>, OpenError> {
    let failed = |what: &str, e: &dyn std::fmt::Display| OpenError::Failed(format!("{what}: {e}"));
    let info = nusb::list_devices()
        .wait()
        .map_err(|e| failed("couldn't list USB devices", &e))?
        .find(|d| d.vendor_id() == VENDOR && d.product_id() == PRODUCT)
        .ok_or(OpenError::NotFound)?;
    if info.speed() == Some(Speed::Full) {
        return Err(OpenError::Failed(FULL_SPEED.into()));
    }
    let has_interface = info.interfaces().any(|i| {
        i.interface_number() == INTERFACE && (i.class(), i.subclass(), i.protocol()) == CLASS
    });
    if !has_interface {
        return Err(OpenError::Failed(format!(
            "this {VENDOR:04x}:{PRODUCT:04x} device has no DJI interface {INTERFACE}"
        )));
    }

    let device = info
        .open()
        .wait()
        .map_err(|e| failed("couldn't open the goggles", &e))?;
    let interface = device
        .detach_and_claim_interface(INTERFACE)
        .wait()
        .map_err(|e| {
            failed(
                "couldn't claim the goggles' interface (is DJI Assistant open?)",
                &e,
            )
        })?;
    let mut reader = interface
        .endpoint::<Bulk, In>(IN)
        .map_err(|e| failed("no bulk IN endpoint", &e))?;
    let writer = interface
        .endpoint::<Bulk, Out>(OUT)
        .map_err(|e| failed("no bulk OUT endpoint", &e))?;
    for _ in 0..READS_QUEUED {
        let buffer = reader.allocate(READ_SIZE);
        reader.submit(buffer);
    }
    Ok(Box::new(Nusb {
        reader: Mutex::new(reader),
        writer: Mutex::new(writer),
    }))
}

impl Transport for Nusb {
    fn read(&self, timeout: Duration) -> io::Result<Vec<u8>> {
        let mut reader = self.reader.lock().unwrap();
        // Not cancelled on timeout, which could lose data mid-transfer
        let Some(Completion {
            buffer,
            actual_len,
            status,
        }) = reader.wait_next_complete(timeout)
        else {
            return Ok(Vec::new());
        };
        let data = buffer[..actual_len].to_vec();
        reader.submit(buffer);
        match status {
            Ok(()) => Ok(data),
            Err(e) => Err(error(e)),
        }
    }

    fn write(&self, data: &[u8]) -> io::Result<()> {
        let mut writer = self.writer.lock().unwrap();
        for chunk in data.chunks(WRITE_SIZE) {
            let done = writer.transfer_blocking(chunk.to_vec().into(), WRITE_TIMEOUT);
            done.status.map_err(error)?;
        }
        Ok(())
    }
}

fn error(e: TransferError) -> io::Error {
    let kind = match e {
        TransferError::Cancelled => io::ErrorKind::TimedOut,
        TransferError::Disconnected => io::ErrorKind::NotConnected,
        _ => io::ErrorKind::Other,
    };
    io::Error::new(kind, e)
}
