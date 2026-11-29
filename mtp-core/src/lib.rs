//! MTP (Media Transfer Protocol) over USB.
//!
//! Device discovery, the PTP/MTP session, folder listing and downloads.
//! No UI dependencies, so it can be reused outside the Tauri app.
//!
//! ```no_run
//! let devices = mtp_core::list_devices()?;
//! let mut phone = devices[0].open()?;
//! phone.open_session()?;
//! for s in phone.storages()? {
//!     println!("{}: {} bytes free", s.info.description, s.info.free_space_bytes);
//! }
//! # Ok::<(), mtp_core::Error>(())
//! ```

pub mod codes;
pub mod container;
mod device;
mod error;
pub mod types;

pub use device::{list_devices, watch_usb, MtpDevice, MtpDeviceInfo, Reply, UsbEvent};
pub use error::{Error, Result};
pub use nusb::DeviceId;
pub use types::{DeviceInfo, Object, ObjectInfo, Storage, StorageInfo};

/// Crate version, exposed so the app can show it.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
