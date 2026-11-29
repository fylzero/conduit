//! Tauri commands wrapping mtp-core. MTP is blocking and allows one
//! operation at a time, so every command takes the device lock on a
//! blocking thread. A USB watcher tells the page when a phone is plugged in
//! or the connected one goes away.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mtp_core::{DeviceId, MtpDevice, UsbEvent};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::settings::{self, SettingsState};

#[derive(Default, Clone)]
pub struct Phone {
    device: Arc<Mutex<Option<MtpDevice>>>,
    /// USB id of the connected phone, so an unplug can be matched to it.
    /// Kept outside `device` so the watcher can read it during a download.
    connected_id: Arc<Mutex<Option<DeviceId>>>,
    cancel: Arc<AtomicBool>,
    /// Bumped on every plug-in, so only the last of a burst is acted on.
    plug_generation: Arc<AtomicU64>,
}

/// Emitted when an MTP phone appears and nothing is connected.
pub const PHONE_CONNECTED: &str = "phone-connected";
/// Emitted when the connected phone is unplugged.
pub const PHONE_DISCONNECTED: &str = "phone-disconnected";
/// A phone enumerates several times while it starts up or switches USB
/// mode; wait this long after the last plug-in before looking.
const SETTLE: Duration = Duration::from_millis(1200);

impl Phone {
    fn set_connected(&self, id: Option<DeviceId>) {
        if let Ok(mut guard) = self.connected_id.lock() {
            *guard = id;
        }
    }

    fn connected(&self) -> Option<DeviceId> {
        self.connected_id.lock().ok().and_then(|g| *g)
    }
}

/// Watch USB on a background thread for the life of the app.
pub fn watch(app: AppHandle, phone: Phone) {
    std::thread::spawn(move || {
        let events = match mtp_core::watch_usb() {
            Ok(events) => events,
            Err(e) => {
                eprintln!("USB watching is unavailable: {e}");
                return;
            }
        };
        for event in events {
            match event {
                UsbEvent::Disconnected(id) if phone.connected() == Some(id) => {
                    phone.set_connected(None);
                    // A download may hold the lock until its transfer fails,
                    // so drop the session off this thread.
                    let device = phone.device.clone();
                    std::thread::spawn(move || {
                        if let Ok(mut guard) = device.lock() {
                            *guard = None;
                        }
                    });
                    let _ = app.emit(PHONE_DISCONNECTED, ());
                }
                UsbEvent::Disconnected(_) => {}
                UsbEvent::Connected => {
                    let generation = phone.plug_generation.fetch_add(1, Ordering::SeqCst) + 1;
                    let (app, phone) = (app.clone(), phone.clone());
                    std::thread::spawn(move || {
                        std::thread::sleep(SETTLE);
                        let latest = phone.plug_generation.load(Ordering::SeqCst) == generation;
                        if !latest || phone.connected().is_some() {
                            return;
                        }
                        // Only tell the page about phones, not every mouse or drive.
                        if mtp_core::list_devices().is_ok_and(|found| !found.is_empty()) {
                            let _ = app.emit(PHONE_CONNECTED, ());
                        }
                    });
                }
            }
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSummary {
    name: String,
    storages: Vec<StorageSummary>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSummary {
    id: u32,
    label: String,
    free_bytes: u64,
    capacity_bytes: u64,
    read_only: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    handle: u32,
    name: String,
    is_folder: bool,
    size: u64,
    /// MTP date string, "YYYYMMDDThhmmss[...]"; the UI formats it.
    modified: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    handle: u32,
    name: String,
    size: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    index: usize,
    count: usize,
    name: String,
    done: u64,
    total: u64,
}

/// Run `f` with the open device on a blocking thread.
async fn with_device<T: Send + 'static>(
    phone: &Phone,
    f: impl FnOnce(&mut MtpDevice) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let device = phone.device.clone();
    let phone = phone.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = device
            .lock()
            .map_err(|_| "device lock poisoned".to_string())?;
        let dev = guard.as_mut().ok_or("No phone connected.")?;
        let result = f(dev);
        // A USB-level failure usually means the cable came out; drop the
        // device so the next connect starts fresh.
        if let Err(e) = &result {
            if e.starts_with("USB") || e.contains("timed out") {
                *guard = None;
                phone.set_connected(None);
            }
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn connect(phone: State<'_, Phone>) -> Result<DeviceSummary, String> {
    let device = phone.device.clone();
    let phone = phone.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = device
            .lock()
            .map_err(|_| "device lock poisoned".to_string())?;
        *guard = None; // close any previous session first
        phone.set_connected(None);

        let found = mtp_core::list_devices().map_err(|e| e.to_string())?;
        let info = found.first().ok_or(
            "No phone found. Plug it in, unlock it, and set USB mode to \"Transferring files\".",
        )?;
        let mut dev = info.open().map_err(|e| e.to_string())?;
        let device_info = dev.device_info().map_err(|e| e.to_string())?;
        dev.open_session().map_err(|e| e.to_string())?;
        let storages = storage_summaries(&mut dev)?;

        let name = if device_info.model.is_empty() {
            info.name()
        } else {
            format!(
                "{} {}",
                capitalize(&device_info.manufacturer),
                device_info.model
            )
        };
        *guard = Some(dev);
        phone.set_connected(Some(info.id()));
        Ok(DeviceSummary { name, storages })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn storage_summaries(dev: &mut MtpDevice) -> Result<Vec<StorageSummary>, String> {
    Ok(dev
        .storages()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|s| StorageSummary {
            id: s.id,
            label: if s.info.volume_label.is_empty() {
                s.info.description.clone()
            } else {
                s.info.volume_label.clone()
            },
            free_bytes: s.info.free_space_bytes,
            capacity_bytes: s.info.max_capacity,
            read_only: s.info.is_read_only(),
        })
        .collect())
}

/// Re-read the storages on the open session: they appear once a locked
/// phone is unlocked, and free space changes as files come and go.
#[tauri::command]
pub async fn refresh_storages(phone: State<'_, Phone>) -> Result<Vec<StorageSummary>, String> {
    with_device(&phone, storage_summaries).await
}

#[tauri::command]
pub async fn disconnect(phone: State<'_, Phone>) -> Result<(), String> {
    let device = phone.device.clone();
    phone.set_connected(None);
    tauri::async_runtime::spawn_blocking(move || {
        if let Ok(mut guard) = device.lock() {
            *guard = None;
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_folder(
    phone: State<'_, Phone>,
    storage_id: u32,
    parent: Option<u32>,
) -> Result<Vec<Entry>, String> {
    with_device(&phone, move |dev| {
        let mut entries: Vec<Entry> = dev
            .list(storage_id, parent)
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|o| Entry {
                handle: o.handle,
                is_folder: o.info.is_folder(),
                name: o.info.filename,
                size: o.info.size,
                modified: o.info.date_modified,
            })
            .collect();
        entries.sort_by(|a, b| {
            (!a.is_folder, a.name.to_lowercase()).cmp(&(!b.is_folder, b.name.to_lowercase()))
        });
        Ok(entries)
    })
    .await
}

/// Download files into the download folder from settings (Downloads by
/// default), one after another. Emits `download-progress` events and
/// returns the saved paths.
#[tauri::command]
pub async fn download(
    app: AppHandle,
    phone: State<'_, Phone>,
    prefs: State<'_, SettingsState>,
    items: Vec<DownloadItem>,
) -> Result<Vec<PathBuf>, String> {
    let current = prefs.0.lock().unwrap().clone();
    let dir = settings::download_dir(&app, &current)?;
    if !dir.is_dir() {
        return Err(format!(
            "The download folder {} doesn't exist. Choose another in Settings.",
            dir.display()
        ));
    }
    phone.cancel.store(false, Ordering::SeqCst);
    let cancel = phone.cancel.clone();

    with_device(&phone, move |dev| {
        let count = items.len();
        let mut saved = Vec::new();
        for (index, item) in items.into_iter().enumerate() {
            let dest = unique_path(&dir, &item.name);
            let file = File::create(&dest)
                .map_err(|e| format!("Could not create {}: {e}", dest.display()))?;
            let mut out = BufWriter::with_capacity(1 << 20, file);

            let mut last_emit = 0u64;
            let result = dev.download(item.handle, item.size, &mut out, &mut |done| {
                // ~100 updates per file is plenty for a progress bar.
                if done - last_emit >= (item.size / 100).max(1 << 20) || done == item.size {
                    last_emit = done;
                    let _ = app.emit(
                        "download-progress",
                        Progress {
                            index,
                            count,
                            name: item.name.clone(),
                            done,
                            total: item.size,
                        },
                    );
                }
                !cancel.load(Ordering::SeqCst)
            });
            let result =
                result.and_then(|_| std::io::Write::flush(&mut out).map_err(mtp_core::Error::Io));
            drop(out);

            if let Err(e) = result {
                let _ = std::fs::remove_file(&dest); // no half-written files
                return Err(match e {
                    mtp_core::Error::Cancelled => "Download cancelled.".to_string(),
                    other => format!("{}: {other}", item.name),
                });
            }
            saved.push(dest);
        }
        Ok(saved)
    })
    .await
}

#[tauri::command]
pub fn cancel_download(phone: State<'_, Phone>) {
    phone.cancel.store(true, Ordering::SeqCst);
}

/// `dir/name`, or `dir/name (1).ext` and so on if that already exists.
fn unique_path(dir: &Path, name: &str) -> PathBuf {
    // Device filenames should never contain separators, but don't trust it.
    let name = name.replace(['/', ':'], "_");
    let candidate = dir.join(&name);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.clone(), String::new()),
    };
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_path_adds_a_counter() {
        let dir = std::env::temp_dir().join(format!("conduit-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(unique_path(&dir, "a.jpg"), dir.join("a.jpg"));
        std::fs::write(dir.join("a.jpg"), b"").unwrap();
        assert_eq!(unique_path(&dir, "a.jpg"), dir.join("a (1).jpg"));
        std::fs::write(dir.join("a (1).jpg"), b"").unwrap();
        assert_eq!(unique_path(&dir, "a.jpg"), dir.join("a (2).jpg"));
        assert_eq!(unique_path(&dir, "../x"), dir.join(".._x"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn capitalizes_manufacturer() {
        assert_eq!(capitalize("samsung"), "Samsung");
        assert_eq!(capitalize(""), "");
    }
}
