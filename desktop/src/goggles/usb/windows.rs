//! DJI's driver is libusb-win32, reachable only through its own DLL. DJI's
//! build adds a field to the device structure, so the DLL's hash is checked
//! before its layout is trusted

use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use super::{
    CLASS, FULL_SPEED, IN, INTERFACE, OUT, OpenError, PRODUCT, Transport, VENDOR, WRITE_SIZE,
    WRITE_TIMEOUT,
};

const DLL: &str = "libusb0_device.dll";
/// DJI driver 5.0.0.7, x64
const VERIFIED_SHA256: &str = "d2c16bd7c7fb2344408259fd083c8fdbeda3b096b8c9d07e48848e99fc2c3743";
const READ_SIZE: usize = 16 * 1024;
/// Reads kept waiting on the goggles, so none is ever cancelled
const QUEUED: usize = 4;
/// libusb-win32's -ETIMEDOUT
const TIMED_OUT: c_int = -116;

const PATH_MAX: usize = 512;

#[repr(C, packed)]
struct Bus {
    next: *mut Bus,
    prev: *mut Bus,
    dirname: [c_char; PATH_MAX],
    devices: *mut Device,
    location: u32,
    root_dev: *mut Device,
}

#[repr(C, packed)]
struct Device {
    next: *mut Device,
    prev: *mut Device,
    filename: [c_char; PATH_MAX],
    /// DJI's addition
    location: [c_char; PATH_MAX],
    bus: *mut Bus,
    descriptor: DeviceDescriptor,
    config: *mut ConfigDescriptor,
    dev: *mut c_void,
    devnum: u8,
    num_children: u8,
    children: *mut *mut Device,
}

#[repr(C, packed)]
struct DeviceDescriptor {
    length: u8,
    descriptor_type: u8,
    bcd_usb: u16,
    class: u8,
    subclass: u8,
    protocol: u8,
    max_packet_size0: u8,
    vendor: u16,
    product: u16,
    bcd_device: u16,
    manufacturer: u8,
    product_string: u8,
    serial_number: u8,
    num_configurations: u8,
}

#[repr(C, packed)]
struct ConfigDescriptor {
    length: u8,
    descriptor_type: u8,
    total_length: u16,
    num_interfaces: u8,
    configuration_value: u8,
    configuration: u8,
    attributes: u8,
    max_power: u8,
    interface: *mut Interface,
    extra: *mut u8,
    extra_length: c_int,
}

#[repr(C, packed)]
struct Interface {
    altsetting: *mut InterfaceDescriptor,
    num_altsetting: c_int,
}

#[repr(C, packed)]
struct InterfaceDescriptor {
    length: u8,
    descriptor_type: u8,
    number: u8,
    alternate_setting: u8,
    num_endpoints: u8,
    class: u8,
    subclass: u8,
    protocol: u8,
    interface: u8,
    endpoint: *mut EndpointDescriptor,
    extra: *mut u8,
    extra_length: c_int,
}

#[repr(C, packed)]
struct EndpointDescriptor {
    length: u8,
    descriptor_type: u8,
    address: u8,
    attributes: u8,
    max_packet_size: u16,
    interval: u8,
    refresh: u8,
    synch_address: u8,
    extra: *mut u8,
    extra_length: c_int,
}

const _: () = assert!(std::mem::offset_of!(Device, descriptor) == 1048);
const _: () = assert!(size_of::<Device>() == 1092);

type Handle = *mut c_void;

struct Api {
    init: unsafe extern "C" fn(),
    find_busses: unsafe extern "C" fn() -> c_int,
    find_devices: unsafe extern "C" fn() -> c_int,
    get_busses: unsafe extern "C" fn() -> *mut Bus,
    open: unsafe extern "C" fn(*mut Device) -> Handle,
    close: unsafe extern "C" fn(Handle) -> c_int,
    set_configuration: unsafe extern "C" fn(Handle, c_int) -> c_int,
    claim_interface: unsafe extern "C" fn(Handle, c_int) -> c_int,
    release_interface: unsafe extern "C" fn(Handle, c_int) -> c_int,
    bulk_write: unsafe extern "C" fn(Handle, c_int, *const c_char, c_int, c_int) -> c_int,
    bulk_setup_async: unsafe extern "C" fn(Handle, *mut *mut c_void, u8) -> c_int,
    submit_async: unsafe extern "C" fn(*mut c_void, *mut c_char, c_int) -> c_int,
    reap_async_nocancel: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    cancel_async: unsafe extern "C" fn(*mut c_void) -> c_int,
    free_async: unsafe extern "C" fn(*mut *mut c_void) -> c_int,
    strerror: unsafe extern "C" fn() -> *const c_char,
}

unsafe impl Send for Api {}
unsafe impl Sync for Api {}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}

fn api() -> Result<&'static Api, OpenError> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(load)
        .as_ref()
        .map_err(|e| OpenError::Failed(e.clone()))
}

fn dll_path() -> PathBuf {
    if let Some(path) = std::env::var_os("DJI_USB_DLL") {
        return path.into();
    }
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(root).join("System32").join(DLL)
}

fn load() -> Result<Api, String> {
    let path = dll_path();
    let bytes = std::fs::read(&path).map_err(|_| {
        format!(
            "DJI's USB driver isn't installed ({} is missing): install DJI Assistant 2 \
             (Consumer Drones Series)",
            path.display()
        )
    })?;
    if hex(&sha256(&bytes)) != VERIFIED_SHA256 {
        return Err(format!(
            "{} isn't the DJI driver 5.0.0.7 this was built against; install it from DJI Assistant 2",
            path.display()
        ));
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let module = unsafe { LoadLibraryW(wide.as_ptr()) };
    if module.is_null() {
        return Err(format!(
            "couldn't load {}: {}",
            path.display(),
            io::Error::last_os_error()
        ));
    }
    let symbol = |name: &CStr| {
        let address = unsafe { GetProcAddress(module, name.as_ptr()) };
        if address.is_null() {
            Err(format!("{} has no {}", DLL, name.to_string_lossy()))
        } else {
            Ok(address)
        }
    };
    unsafe {
        let api = Api {
            init: function(symbol(c"usb_init")?),
            find_busses: function(symbol(c"usb_find_busses")?),
            find_devices: function(symbol(c"usb_find_devices")?),
            get_busses: function(symbol(c"usb_get_busses")?),
            open: function(symbol(c"usb_open")?),
            close: function(symbol(c"usb_close")?),
            set_configuration: function(symbol(c"usb_set_configuration")?),
            claim_interface: function(symbol(c"usb_claim_interface")?),
            release_interface: function(symbol(c"usb_release_interface")?),
            bulk_write: function(symbol(c"usb_bulk_write")?),
            bulk_setup_async: function(symbol(c"usb_bulk_setup_async")?),
            submit_async: function(symbol(c"usb_submit_async")?),
            reap_async_nocancel: function(symbol(c"usb_reap_async_nocancel")?),
            cancel_async: function(symbol(c"usb_cancel_async")?),
            free_async: function(symbol(c"usb_free_async")?),
            strerror: function(symbol(c"usb_strerror")?),
        };
        (api.init)();
        Ok(api)
    }
}

unsafe fn function<F>(address: *mut c_void) -> F {
    assert_eq!(size_of::<F>(), size_of::<*mut c_void>());
    unsafe { std::mem::transmute_copy(&address) }
}

impl Api {
    fn last_error(&self) -> String {
        let text = unsafe { (self.strerror)() };
        if text.is_null() {
            return "unknown error".into();
        }
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .trim()
            .to_string()
    }
}

struct Libusb0 {
    api: &'static Api,
    handle: Handle,
    reads: Mutex<VecDeque<Read>>,
}

struct Read {
    context: *mut c_void,
    buffer: Vec<u8>,
}

unsafe impl Send for Libusb0 {}
unsafe impl Sync for Libusb0 {}

pub fn open() -> Result<Box<dyn Transport>, OpenError> {
    let api = api()?;
    let device = unsafe {
        (api.find_busses)();
        (api.find_devices)();
        find(api)?
    };
    let handle = unsafe { (api.open)(device) };
    if handle.is_null() {
        return Err(OpenError::Failed(format!(
            "couldn't open the goggles: {}",
            api.last_error()
        )));
    }
    let interface = c_int::from(INTERFACE);
    let mut claimed = unsafe { (api.claim_interface)(handle, interface) };
    if claimed < 0 {
        // Older libusb-win32 builds want a configuration chosen first
        unsafe {
            (api.set_configuration)(handle, 1);
            claimed = (api.claim_interface)(handle, interface);
        }
    }
    if claimed < 0 {
        let why = api.last_error();
        unsafe { (api.close)(handle) };
        return Err(OpenError::Failed(format!(
            "couldn't claim the goggles' interface (is DJI Assistant open?): {why}"
        )));
    }
    let transport = Libusb0 {
        api,
        handle,
        reads: Mutex::new(VecDeque::new()),
    };
    for _ in 0..QUEUED {
        let read = transport
            .queue_read()
            .map_err(|e| OpenError::Failed(format!("couldn't read from the goggles: {e}")))?;
        transport.reads.lock().unwrap().push_back(read);
    }
    Ok(Box::new(transport))
}

impl Libusb0 {
    fn queue_read(&self) -> io::Result<Read> {
        let mut context = ptr::null_mut();
        if unsafe { (self.api.bulk_setup_async)(self.handle, &mut context, IN) } < 0 {
            return Err(io::Error::other(self.api.last_error()));
        }
        let mut read = Read {
            context,
            buffer: vec![0; READ_SIZE],
        };
        if let Err(e) = self.submit(&mut read) {
            unsafe { (self.api.free_async)(&mut read.context) };
            return Err(e);
        }
        Ok(read)
    }

    fn submit(&self, read: &mut Read) -> io::Result<()> {
        let n = unsafe {
            (self.api.submit_async)(
                read.context,
                read.buffer.as_mut_ptr().cast(),
                READ_SIZE as c_int,
            )
        };
        if n < 0 {
            return Err(io::Error::other(self.api.last_error()));
        }
        Ok(())
    }
}

/// DJI's driver shows each of the goggles' interfaces as a device of its own
unsafe fn find(api: &Api) -> Result<*mut Device, OpenError> {
    let mut slow = false;
    let mut bus = unsafe { (api.get_busses)() };
    while !bus.is_null() {
        let mut device = unsafe { ptr::addr_of!((*bus).devices).read_unaligned() };
        while !device.is_null() {
            let descriptor = unsafe { ptr::addr_of!((*device).descriptor).read_unaligned() };
            let config = unsafe { ptr::addr_of!((*device).config).read_unaligned() };
            if { descriptor.vendor } == VENDOR
                && { descriptor.product } == PRODUCT
                && descriptor.num_configurations > 0
                && !config.is_null()
            {
                match unsafe { duml_interface(config) } {
                    Some(512) => return Ok(device),
                    Some(_) => slow = true,
                    None => {}
                }
            }
            device = unsafe { ptr::addr_of!((*device).next).read_unaligned() };
        }
        bus = unsafe { ptr::addr_of!((*bus).next).read_unaligned() };
    }
    Err(if slow {
        OpenError::Failed(FULL_SPEED.into())
    } else {
        OpenError::NotFound
    })
}

unsafe fn duml_interface(config: *const ConfigDescriptor) -> Option<u16> {
    let config = unsafe { ptr::read_unaligned(config) };
    for i in 0..usize::from(config.num_interfaces) {
        let interface = unsafe { ptr::read_unaligned(config.interface.add(i)) };
        if interface.num_altsetting < 1 || interface.altsetting.is_null() {
            continue;
        }
        let setting = unsafe { ptr::read_unaligned(interface.altsetting) };
        if setting.number != INTERFACE
            || (setting.class, setting.subclass, setting.protocol) != CLASS
            || setting.num_endpoints != 2
            || setting.endpoint.is_null()
        {
            continue;
        }
        let endpoints: Vec<EndpointDescriptor> = (0..2)
            .map(|e| unsafe { ptr::read_unaligned(setting.endpoint.add(e)) })
            .collect();
        let addresses: Vec<u8> = endpoints.iter().map(|e| e.address).collect();
        if addresses.contains(&OUT) && addresses.contains(&IN) {
            return Some(endpoints[0].max_packet_size);
        }
    }
    None
}

impl Transport for Libusb0 {
    fn read(&self, timeout: Duration) -> io::Result<Vec<u8>> {
        let mut reads = self.reads.lock().unwrap();
        let Some(read) = reads.front_mut() else {
            return Err(io::ErrorKind::NotConnected.into());
        };
        let n =
            unsafe { (self.api.reap_async_nocancel)(read.context, timeout.as_millis() as c_int) };
        match n {
            TIMED_OUT => return Ok(Vec::new()),
            n if n < 0 => return Err(io::Error::other(self.api.last_error())),
            _ => {}
        }
        let data = read.buffer[..n as usize].to_vec();
        self.submit(read)?;
        reads.rotate_left(1);
        Ok(data)
    }

    fn write(&self, data: &[u8]) -> io::Result<()> {
        for chunk in data.chunks(WRITE_SIZE) {
            let n = unsafe {
                (self.api.bulk_write)(
                    self.handle,
                    c_int::from(OUT),
                    chunk.as_ptr().cast(),
                    chunk.len() as c_int,
                    WRITE_TIMEOUT.as_millis() as c_int,
                )
            };
            if n == TIMED_OUT {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the goggles didn't take the data",
                ));
            }
            if n < 0 {
                return Err(io::Error::other(self.api.last_error()));
            }
            if n as usize != chunk.len() {
                return Err(io::Error::other(format!(
                    "short write: {n} of {}",
                    chunk.len()
                )));
            }
        }
        Ok(())
    }
}

impl Drop for Libusb0 {
    fn drop(&mut self) {
        for mut read in self.reads.get_mut().unwrap().drain(..) {
            unsafe {
                (self.api.cancel_async)(read.context);
                (self.api.reap_async_nocancel)(read.context, 100);
                (self.api.free_async)(&mut read.context);
            }
        }
        unsafe {
            (self.api.release_interface)(self.handle, c_int::from(INTERFACE));
            (self.api.close)(self.handle);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());

    for block in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let choice = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(choice)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let majority = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(majority);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for (h, v) in h.iter_mut().zip(v) {
            *h = h.wrapping_add(v);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
#[path = "windows.test.rs"]
mod tests;
