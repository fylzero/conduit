//! PTP/MTP USB container framing and dataset decoding.
//!
//! Every message on the bulk pipes is a container:
//!
//! ```text
//! u32 length (including this 12-byte header)
//! u16 type   (command, data, response, event)
//! u16 code   (operation or response code)
//! u32 transaction id
//! ... payload (u32 params for command/response, raw bytes for data)
//! ```
//!
//! All integers are little-endian.

use crate::error::{Error, Result};

pub const HEADER_LEN: usize = 12;

/// Encode a command or response container with up to five u32 parameters.
pub fn encode(kind: u16, code: u16, transaction_id: u32, params: &[u32]) -> Vec<u8> {
    assert!(params.len() <= 5, "PTP allows at most five parameters");
    let len = HEADER_LEN + params.len() * 4;
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(&(len as u32).to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&code.to_le_bytes());
    out.extend_from_slice(&transaction_id.to_le_bytes());
    for p in params {
        out.extend_from_slice(&p.to_le_bytes());
    }
    out
}

/// Just the 12-byte header, for containers whose payload is streamed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Declared total length; 0xFFFFFFFF means "over 4 GiB, unknown".
    pub length: u32,
    pub kind: u16,
    pub code: u16,
    pub transaction_id: u32,
}

impl Header {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < HEADER_LEN {
            return Err(Error::Protocol(format!(
                "container is {} bytes, shorter than the header",
                bytes.len()
            )));
        }
        let length = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
        if (length as usize) < HEADER_LEN {
            return Err(Error::Protocol(format!(
                "container declares {length} bytes"
            )));
        }
        Ok(Self {
            length,
            kind: u16::from_le_bytes(bytes[4..6].try_into().unwrap()),
            code: u16::from_le_bytes(bytes[6..8].try_into().unwrap()),
            transaction_id: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        })
    }
}

/// A decoded container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub kind: u16,
    pub code: u16,
    pub transaction_id: u32,
    pub payload: Vec<u8>,
}

impl Container {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < HEADER_LEN {
            return Err(Error::Protocol(format!(
                "container is {} bytes, shorter than the header",
                bytes.len()
            )));
        }
        let len = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        if len < HEADER_LEN || len > bytes.len() {
            return Err(Error::Protocol(format!(
                "container says {len} bytes but {} arrived",
                bytes.len()
            )));
        }
        Ok(Self {
            kind: u16::from_le_bytes(bytes[4..6].try_into().unwrap()),
            code: u16::from_le_bytes(bytes[6..8].try_into().unwrap()),
            transaction_id: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            payload: bytes[HEADER_LEN..len].to_vec(),
        })
    }

    /// Response parameters (the payload read as u32s).
    pub fn params(&self) -> Vec<u32> {
        self.payload
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect()
    }
}

/// Cursor over a PTP dataset (the payload of a data container).
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len());
        let Some(end) = end else {
            return Err(Error::Protocol(format!(
                "dataset ended early: wanted {n} bytes at offset {}, have {}",
                self.pos,
                self.buf.len()
            )));
        };
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    /// PTP string: u8 character count (including the NUL, 0 = empty), then
    /// that many UTF-16LE code units.
    pub fn string(&mut self) -> Result<String> {
        let count = self.u8()? as usize;
        if count == 0 {
            return Ok(String::new());
        }
        let raw = self.take(count * 2)?;
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&u| u != 0)
            .collect();
        Ok(String::from_utf16_lossy(&units))
    }

    /// PTP array of u16: u32 count, then elements.
    pub fn u16_array(&mut self) -> Result<Vec<u16>> {
        let n = self.u32()? as usize;
        (0..n).map(|_| self.u16()).collect()
    }

    /// PTP array of u32: u32 count, then elements.
    pub fn u32_array(&mut self) -> Result<Vec<u32>> {
        let n = self.u32()? as usize;
        (0..n).map(|_| self.u32()).collect()
    }
}

#[cfg(test)]
pub(crate) mod test_util {
    /// Writes datasets the way a device would, for tests.
    #[derive(Default)]
    pub struct Writer(pub Vec<u8>);

    impl Writer {
        pub fn u8(mut self, v: u8) -> Self {
            self.0.push(v);
            self
        }
        pub fn u16(mut self, v: u16) -> Self {
            self.0.extend_from_slice(&v.to_le_bytes());
            self
        }
        pub fn u32(mut self, v: u32) -> Self {
            self.0.extend_from_slice(&v.to_le_bytes());
            self
        }
        pub fn u64(mut self, v: u64) -> Self {
            self.0.extend_from_slice(&v.to_le_bytes());
            self
        }
        pub fn string(mut self, s: &str) -> Self {
            if s.is_empty() {
                return self.u8(0);
            }
            let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
            self = self.u8(units.len() as u8);
            for u in units {
                self = self.u16(u);
            }
            self
        }
        pub fn u16_array(mut self, v: &[u16]) -> Self {
            self = self.u32(v.len() as u32);
            for &x in v {
                self = self.u16(x);
            }
            self
        }
        pub fn u32_array(mut self, v: &[u32]) -> Self {
            self = self.u32(v.len() as u32);
            for &x in v {
                self = self.u32(x);
            }
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_util::Writer;
    use super::*;
    use crate::codes::{container_type, op};

    #[test]
    fn encodes_open_session() {
        let bytes = encode(container_type::COMMAND, op::OPEN_SESSION, 0, &[1]);
        assert_eq!(
            bytes,
            [16, 0, 0, 0, 1, 0, 0x02, 0x10, 0, 0, 0, 0, 1, 0, 0, 0]
        );
    }

    #[test]
    fn round_trips_a_response() {
        let bytes = encode(container_type::RESPONSE, 0x2001, 7, &[0x10001, 0x20001]);
        let c = Container::parse(&bytes).unwrap();
        assert_eq!(c.kind, container_type::RESPONSE);
        assert_eq!(c.code, 0x2001);
        assert_eq!(c.transaction_id, 7);
        assert_eq!(c.params(), vec![0x10001, 0x20001]);
    }

    #[test]
    fn ignores_bytes_past_declared_length() {
        let mut bytes = encode(container_type::RESPONSE, 0x2001, 1, &[]);
        bytes.extend_from_slice(&[0xAA; 4]);
        assert!(Container::parse(&bytes).unwrap().payload.is_empty());
    }

    #[test]
    fn rejects_truncated_container() {
        let mut bytes = encode(container_type::RESPONSE, 0x2001, 1, &[5]);
        bytes.pop();
        assert!(Container::parse(&bytes).is_err());
        assert!(Container::parse(&bytes[..8]).is_err());
    }

    #[test]
    fn reads_strings_and_arrays() {
        let data = Writer::default()
            .string("Pixel 9")
            .string("")
            .string("日本")
            .u16_array(&[0x1001, 0x1002])
            .u32_array(&[0x10001])
            .0;
        let mut r = Reader::new(&data);
        assert_eq!(r.string().unwrap(), "Pixel 9");
        assert_eq!(r.string().unwrap(), "");
        assert_eq!(r.string().unwrap(), "日本");
        assert_eq!(r.u16_array().unwrap(), vec![0x1001, 0x1002]);
        assert_eq!(r.u32_array().unwrap(), vec![0x10001]);
        assert!(r.u8().is_err());
    }

    #[test]
    fn huge_array_count_errors_instead_of_allocating() {
        let data = Writer::default().u32(u32::MAX).0;
        assert!(Reader::new(&data).u32_array().is_err());
    }
}
