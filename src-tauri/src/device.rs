//! One phone, reached over USB (MTP) or WiFi (ADB wireless debugging).
//! The commands work in storages, numbered folders and files ("handles")
//! and byte streams, which both routes provide, so browsing, downloads,
//! delete and Offload don't care which one is in use.

use std::io::Write;

use mtp_core::MtpDevice;

use crate::adb::AdbDevice;

pub enum Device {
    Usb(MtpDevice),
    Wifi(Box<AdbDevice>),
}

/// A storage on the phone: its own storage, or an SD card.
pub struct StorageEntry {
    pub id: u32,
    pub label: String,
    pub free_bytes: u64,
    pub capacity_bytes: u64,
    pub read_only: bool,
    pub removable: bool,
}

/// A file or folder in a listing.
pub struct Item {
    pub handle: u32,
    pub name: String,
    pub is_folder: bool,
    pub size: u64,
    /// "YYYYMMDDThhmmss", as MTP dates look; the page formats it.
    pub modified: String,
}

/// What went wrong talking to the phone.
#[derive(Debug)]
pub enum DevError {
    Cancelled,
    /// The phone or its connection is gone; nothing else will work.
    Lost(String),
    /// This one thing failed, like a file the phone won't hand over.
    Failed(String),
}

impl std::fmt::Display for DevError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DevError::Cancelled => f.write_str("cancelled"),
            DevError::Lost(m) | DevError::Failed(m) => f.write_str(m),
        }
    }
}

impl From<mtp_core::Error> for DevError {
    fn from(e: mtp_core::Error) -> Self {
        use mtp_core::Error as E;
        match e {
            E::Cancelled => DevError::Cancelled,
            E::Usb(_) | E::Transfer(_) | E::Timeout => DevError::Lost(e.to_string()),
            other => DevError::Failed(other.to_string()),
        }
    }
}

/// Words every lost-connection error contains, over USB or WiFi, so the
/// commands and the page can tell it from one file going wrong.
pub fn is_lost(message: &str) -> bool {
    message.starts_with("USB")
        || message.contains("timed out")
        || message.contains("No phone connected")
        || message.contains(crate::adb::LOST)
}

impl Device {
    pub fn storages(&mut self) -> Result<Vec<StorageEntry>, DevError> {
        match self {
            Device::Usb(dev) => Ok(dev
                .storages()?
                .into_iter()
                .map(|s| StorageEntry {
                    id: s.id,
                    label: mtp_storage_label(&s.info),
                    free_bytes: s.info.free_space_bytes,
                    capacity_bytes: s.info.max_capacity,
                    read_only: s.info.is_read_only(),
                    removable: s.info.is_removable(),
                })
                .collect()),
            Device::Wifi(dev) => dev.storages(),
        }
    }

    /// The files and folders in `parent`, or at the top of the storage.
    pub fn list(&mut self, storage_id: u32, parent: Option<u32>) -> Result<Vec<Item>, DevError> {
        match self {
            Device::Usb(dev) => Ok(dev
                .list(storage_id, parent)?
                .into_iter()
                .map(|o| Item {
                    handle: o.handle,
                    is_folder: o.info.is_folder(),
                    name: o.info.filename,
                    size: o.info.size,
                    modified: o.info.date_modified,
                })
                .collect()),
            Device::Wifi(dev) => dev.list(storage_id, parent),
        }
    }

    /// Stream a file into `out`. `progress` hears the bytes done so far and
    /// returns `false` to cancel.
    pub fn download(
        &mut self,
        handle: u32,
        size: u64,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<(), DevError> {
        match self {
            Device::Usb(dev) => dev
                .download(handle, size, out, progress)
                .map(|_| ())
                .map_err(Into::into),
            Device::Wifi(dev) => dev.download(handle, size, out, progress),
        }
    }

    /// Delete a file, or a folder with everything in it.
    pub fn delete(
        &mut self,
        storage_id: u32,
        handle: u32,
        is_folder: bool,
    ) -> Result<(), DevError> {
        match self {
            Device::Usb(dev) => mtp_delete(dev, storage_id, handle, is_folder),
            Device::Wifi(dev) => dev.delete(handle),
        }
    }
}

/// The name shown for an MTP storage, and the one offload folders refer to.
fn mtp_storage_label(info: &mtp_core::StorageInfo) -> String {
    if info.volume_label.is_empty() {
        info.description.clone()
    } else {
        info.volume_label.clone()
    }
}

/// Android deletes a folder with its contents in one go. If a device
/// refuses, empty the folder first and try once more.
fn mtp_delete(
    dev: &mut MtpDevice,
    storage_id: u32,
    handle: u32,
    is_folder: bool,
) -> Result<(), DevError> {
    match dev.delete(handle) {
        Ok(()) => Ok(()),
        Err(mtp_core::Error::Response { .. }) if is_folder => {
            for child in dev.list(storage_id, Some(handle))? {
                mtp_delete(dev, storage_id, child.handle, child.info.is_folder())?;
            }
            Ok(dev.delete(handle)?)
        }
        Err(e) => Err(e.into()),
    }
}
