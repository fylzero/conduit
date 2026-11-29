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

    /// An SD card or USB drive rather than built-in storage. PTP storage
    /// types: 1 fixed ROM, 2 removable ROM, 3 fixed RAM, 4 removable RAM.
    pub fn is_removable(&self) -> bool {
        matches!(self.storage_type, 2 | 4)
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

/// GetObjectInfo dataset (PTP 5.5.2): one file or folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectInfo {
    pub storage_id: u32,
    pub format: u16,
    pub protection_status: u16,
    /// Size as reported in the dataset; 0xFFFFFFFF for files over 4 GiB.
    pub compressed_size: u32,
    /// Real size. Equals `compressed_size` unless the device listing
    /// replaced it with the 64-bit ObjectSize property.
    pub size: u64,
    pub parent: u32,
    pub filename: String,
    /// "YYYYMMDDThhmmss", optionally followed by ".s", "Z" or "±hhmm".
    /// Empty if the device does not say.
    pub date_created: String,
    pub date_modified: String,
}

impl ObjectInfo {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Reader::new(data);
        let storage_id = r.u32()?;
        let format = r.u16()?;
        let protection_status = r.u16()?;
        let compressed_size = r.u32()?;
        let _thumb_format = r.u16()?;
        let _thumb_size = r.u32()?;
        let _thumb_width = r.u32()?;
        let _thumb_height = r.u32()?;
        let _image_width = r.u32()?;
        let _image_height = r.u32()?;
        let _image_bit_depth = r.u32()?;
        let parent = r.u32()?;
        let _association_type = r.u16()?;
        let _association_desc = r.u32()?;
        let _sequence_number = r.u32()?;
        let filename = r.string()?;
        let date_created = r.string()?;
        let date_modified = r.string()?;
        // Keywords follow; some devices omit them, so they are not read.
        Ok(Self {
            storage_id,
            format,
            protection_status,
            compressed_size,
            size: compressed_size as u64,
            parent,
            filename,
            date_created,
            date_modified,
        })
    }

    pub fn is_folder(&self) -> bool {
        self.format == crate::codes::format::ASSOCIATION
    }
}

/// A file or folder with its handle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    pub handle: u32,
    pub info: ObjectInfo,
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
        assert!(!s.is_removable());
    }

    #[test]
    fn truncated_device_info_is_an_error() {
        let data = Writer::default().u16(100).u32(6).0;
        assert!(DeviceInfo::parse(&data).is_err());
    }

    fn object_info_bytes(format: u16, size: u32, name: &str) -> Vec<u8> {
        Writer::default()
            .u32(0x10001)
            .u16(format)
            .u16(0)
            .u32(size)
            .u16(0)
            .u32(0)
            .u32(0)
            .u32(0)
            .u32(0)
            .u32(0)
            .u32(0)
            .u32(0xFFFF_FFFF)
            .u16(if format == 0x3001 { 1 } else { 0 })
            .u32(0)
            .u32(0)
            .string(name)
            .string("")
            .string("20250102T030405")
            .0
    }

    #[test]
    fn parses_folder_object_info() {
        let info = ObjectInfo::parse(&object_info_bytes(0x3001, 0, "DCIM")).unwrap();
        assert!(info.is_folder());
        assert_eq!(info.filename, "DCIM");
        assert_eq!(info.parent, 0xFFFF_FFFF);
        assert_eq!(info.date_modified, "20250102T030405");
        assert_eq!(info.date_created, "");
    }

    #[test]
    fn parses_file_object_info_without_keywords() {
        let info = ObjectInfo::parse(&object_info_bytes(0x3801, 1234, "IMG_0001.jpg")).unwrap();
        assert!(!info.is_folder());
        assert_eq!(info.size, 1234);
        assert_eq!(info.storage_id, 0x10001);
    }
}
