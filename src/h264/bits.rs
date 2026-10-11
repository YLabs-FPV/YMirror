use anyhow::{Context, Result, ensure};

pub struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// Bits read so far
    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn bit(&mut self) -> Result<u32> {
        let byte = self.data.get(self.pos >> 3).context("ran out of bits")?;
        let bit = (byte >> (7 - (self.pos & 7))) & 1;
        self.pos += 1;
        Ok(bit as u32)
    }

    pub fn bits(&mut self, count: u32) -> Result<u32> {
        let mut value = 0;
        for _ in 0..count {
            value = (value << 1) | self.bit()?;
        }
        Ok(value)
    }

    /// Unsigned Exp-Golomb, ue(v)
    pub fn ue(&mut self) -> Result<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            ensure!(zeros < 32, "Exp-Golomb code too long");
        }
        Ok((1 << zeros) - 1 + self.bits(zeros)?)
    }

    /// Signed Exp-Golomb, se(v)
    pub fn se(&mut self) -> Result<i32> {
        let code = self.ue()? as i64;
        let value = if code & 1 == 1 {
            (code + 1) / 2
        } else {
            -(code / 2)
        };
        Ok(value as i32)
    }

    /// Whether anything but the closing stop bit is left, more_rbsp_data()
    pub fn more_data(&self) -> bool {
        let stop = (0..self.data.len() * 8)
            .rev()
            .find(|i| self.data[i >> 3] >> (7 - (i & 7)) & 1 == 1);
        stop.is_some_and(|stop| self.pos < stop)
    }
}

#[derive(Default)]
pub struct BitWriter {
    bytes: Vec<u8>,
    count: usize,
}

impl BitWriter {
    pub fn bit(&mut self, bit: u32) {
        if self.count.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if bit != 0 {
            *self.bytes.last_mut().unwrap() |= 0x80 >> (self.count % 8);
        }
        self.count += 1;
    }

    pub fn bits(&mut self, value: u32, count: u32) {
        for i in (0..count).rev() {
            self.bit((value >> i) & 1);
        }
    }

    pub fn ue(&mut self, value: u32) {
        let code = value as u64 + 1;
        let len = 64 - code.leading_zeros();
        self.bits(0, len - 1);
        for i in (0..len).rev() {
            self.bit((code >> i) as u32 & 1);
        }
    }

    pub fn se(&mut self, value: i32) {
        let value = value as i64;
        let code = if value > 0 { 2 * value - 1 } else { -2 * value };
        self.ue(code as u32);
    }

    /// One-bits up to the byte boundary, which is how a CABAC slice header
    /// ends. Nothing when already there
    pub fn align(&mut self) {
        while !self.count.is_multiple_of(8) {
            self.bit(1);
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// A NAL's payload without the bytes that keep start codes from appearing
/// in it (00 00 03 becomes 00 00)
pub fn unescape(nal: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nal.len());
    let mut i = 0;
    while i < nal.len() {
        if i + 2 < nal.len() && nal[i..i + 3] == [0, 0, 3] {
            out.extend_from_slice(&[0, 0]);
            i += 3;
        } else {
            out.push(nal[i]);
            i += 1;
        }
    }
    out
}

/// The reverse of `unescape`
pub fn escape(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + payload.len() / 64 + 8);
    let mut zeros = 0;
    for &byte in payload {
        if zeros >= 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    out
}

#[cfg(test)]
#[path = "bits.test.rs"]
mod tests;
