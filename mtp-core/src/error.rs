use crate::codes::response;

/// Everything that can go wrong talking to a device.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("USB error: {0}")]
    Usb(#[from] nusb::Error),

    #[error("USB transfer failed: {0}")]
    Transfer(#[from] nusb::transfer::TransferError),

    /// Another process holds the device's MTP interface. On macOS this is
    /// usually Google's Android File Transfer (its agent auto-launches the
    /// app on plug-in) or `ptpcamerad` (Image Capture / Photos).
    #[error(
        "the phone is in use by another app; quit Android File Transfer (and its menu bar agent), \
         Photos and Image Capture, then reconnect the phone"
    )]
    InterfaceBusy,

    #[error("the device timed out")]
    Timeout,

    #[error("the phone refused {} ({})", crate::codes::op_description(*.op), response::name(*.code))]
    Response { op: u16, code: u16 },

    #[error("could not write file: {0}")]
    Io(std::io::Error),

    #[error("cancelled")]
    Cancelled,

    #[error("malformed data from device: {0}")]
    Protocol(String),
}

pub type Result<T> = std::result::Result<T, Error>;
