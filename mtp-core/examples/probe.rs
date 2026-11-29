//! Find connected Android phones, open an MTP session and list storage.
//!
//!     cargo run -p mtp-core --example probe

use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> mtp_core::Result<()> {
    let devices = mtp_core::list_devices()?;
    if devices.is_empty() {
        println!("No MTP devices found.");
        println!("Plug in the phone, unlock it, and set USB mode to \"File transfer\".");
        return Ok(());
    }

    for d in &devices {
        println!(
            "{}  [{:04x}:{:04x}, interface {}]",
            d.name(),
            d.vendor_id,
            d.product_id,
            d.interface
        );

        let mut phone = d.open()?;
        let info = phone.device_info()?;
        println!(
            "  {} {} (version {}, serial {})",
            info.manufacturer, info.model, info.device_version, info.serial_number
        );
        println!("  extensions: {}", info.vendor_extension_desc.trim());
        println!(
            "  {} operations supported{}",
            info.operations_supported.len(),
            if info.supports(mtp_core::codes::op::GET_PARTIAL_OBJECT_64) {
                ", including Android 64-bit partial reads"
            } else {
                ""
            }
        );

        phone.open_session()?;
        let storages = phone.storages()?;
        if storages.is_empty() {
            println!("  No storage visible. Unlock the phone and run this again.");
        }
        for s in storages {
            let label = if s.info.volume_label.is_empty() {
                &s.info.description
            } else {
                &s.info.volume_label
            };
            println!(
                "  storage 0x{:08x}: {}, {} free of {}{}",
                s.id,
                label,
                gb(s.info.free_space_bytes),
                gb(s.info.max_capacity),
                if s.info.is_read_only() {
                    " (read-only)"
                } else {
                    ""
                }
            );
        }
        phone.close_session()?;
    }
    Ok(())
}

fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}
