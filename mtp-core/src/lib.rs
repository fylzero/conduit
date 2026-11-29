//! MTP (Media Transfer Protocol) over USB.
//!
//! This crate will hold device discovery, the PTP/MTP session and the
//! object operations (list, download, upload, delete). It has no UI
//! dependencies so it can be reused outside the Tauri app.

/// Crate version, exposed so the app can show it.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::version().is_empty());
    }
}
