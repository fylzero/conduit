//! Datasets returned by the device.

use crate::container::Reader;
use crate::error::Result;

/// GetDeviceInfo dataset (PTP 5.5.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub standard_version: u16,
    pub vendor_extension_id: u32,
    pub vendor_extension_version: u16,
    pub vendor_extension_desc: String,
    pub functional_mode: u16,
    pub operations_supported: Vec<u16>,
    pub events_supported: Vec<u16>,
    pub device_properties_supported: Vec<u16>,
    pub capture_formats: Vec<u16>,
    pub playback_formats: Vec<u16>,
    pub manufacturer: String,
    pub model: String,
    pub device_version: String,
    pub serial_number: String,
}

impl DeviceInfo {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Reader::new(data);
        Ok(Self {
            standard_version: r.u16()?,
            vendor_extension_id: r.u32()?,
            vendor_extension_version: r.u16()?,
            vendor_extension_desc: r.string()?,
            functional_mode: r.u16()?,
            operations_supported: r.u16_array()?,
            events_supported: r.u16_array()?,
            device_properties_supported: r.u16_array()?,
            capture_formats: r.u16_array()?,
            playback_formats: r.u16_array()?,
            manufacturer: r.string()?,
            model: r.string()?,
            device_version: r.string()?,
            serial_number: r.string()?,
        })
    }

    pub fn supports(&self, op: u16) -> bool {
        self.operations_supported.contains(&op)
    }

    /// Whether this looks like Android's MTP stack. Stock Android advertises
    /// "android.com" in the vendor extension string, but Samsung replaces
    /// it with its own, so also accept Android's GetPartialObject64.
    pub fn is_android(&self) -> bool {
        self.vendor_extension_desc.contains("android.com")
            || self.supports(crate::codes::op::GET_PARTIAL_OBJECT_64)
    }
}

/// GetStorageInfo dataset (PTP 5.5.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageInfo {
    pub storage_type: u16,
    pub filesystem_type: u16,
    pub access_capability: u16,
    pub max_capacity: u64,
    pub free_space_bytes: u64,
    pub free_space_objects: u32,
    pub description: String,
    pub volume_label: String,
}

impl StorageInfo {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Reader::new(data);
        Ok(Self {
            storage_type: r.u16()?,
            filesystem_type: r.u16()?,
            access_capability: r.u16()?,
            max_capacity: r.u64()?,
            free_space_bytes: r.u64()?,
            free_space_objects: r.u32()?,
            description: r.string()?,
            volume_label: r.string()?,
        })
    }

    /// 0 = read-write, 1 = read-only without delete, 2 = read-only with delete.
    pub fn is_read_only(&self) -> bool {
        self.access_capability != 0
    }
}

/// A storage on the device (internal storage, SD card) with its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Storage {
    pub id: u32,
    pub info: StorageInfo,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::test_util::Writer;

    #[test]
    fn parses_android_device_info() {
        let data = Writer::default()
            .u16(100)
            .u32(6)
            .u16(100)
            .string("microsoft.com: 1.0; android.com: 1.0;")
            .u16(0)
            .u16_array(&[0x1001, 0x1002, 0x1004, 0x95C1])
            .u16_array(&[0x4002])
            .u16_array(&[0xD401])
            .u16_array(&[])
            .u16_array(&[0x3000, 0x3801])
            .string("Google")
            .string("Pixel 9")
            .string("1.0")
            .string("ABC123")
            .0;
        let info = DeviceInfo::parse(&data).unwrap();
        assert!(info.is_android());
        assert!(info.supports(0x95C1));
        assert_eq!(info.manufacturer, "Google");
        assert_eq!(info.model, "Pixel 9");
        assert_eq!(info.serial_number, "ABC123");
        assert_eq!(info.playback_formats, vec![0x3000, 0x3801]);
    }

    #[test]
    fn parses_storage_info() {
        let data = Writer::default()
            .u16(3)
            .u16(2)
            .u16(0)
            .u64(256_000_000_000)
            .u64(100_000_000_000)
            .u32(0xFFFF_FFFF)
            .string("Internal shared storage")
            .string("")
            .0;
        let s = StorageInfo::parse(&data).unwrap();
        assert_eq!(s.description, "Internal shared storage");
        assert_eq!(s.max_capacity, 256_000_000_000);
        assert!(!s.is_read_only());
    }

    #[test]
    fn truncated_device_info_is_an_error() {
        let data = Writer::default().u16(100).u32(6).0;
        assert!(DeviceInfo::parse(&data).is_err());
    }
}
