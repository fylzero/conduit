//! Tauri commands for the connected phone, over USB (MTP) or WiFi (ADB,
//! see wifi.rs). Both are blocking and do one thing at a time, so every
//! command takes the device lock on a blocking thread. A USB watcher tells
//! the page when a phone is plugged in or the connected one goes away.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mtp_core::{DeviceId, UsbEvent};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::adb::{AdbDevice, ConnectError};
use crate::device::{is_lost, DevError, Device};
use crate::settings::{self, SettingsState};
use crate::wifi::Wifi;

#[derive(Default, Clone)]
pub struct Phone {
    device: Arc<Mutex<Option<Device>>>,
    /// USB id of the connected phone, so an unplug can be matched to it.
    /// Kept outside `device` so the watcher can read it during a download.
    connected_id: Arc<Mutex<Option<DeviceId>>>,
    /// Bonjour name of the phone connected over WiFi, likewise.
    wifi_name: Arc<Mutex<Option<String>>>,
    pub(crate) cancel: Arc<AtomicBool>,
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

    fn set_wifi(&self, name: Option<String>) {
        if let Ok(mut guard) = self.wifi_name.lock() {
            *guard = name;
        }
    }

    pub fn wifi_name(&self) -> Option<String> {
        self.wifi_name.lock().ok().and_then(|g| g.clone())
    }

    /// Whether a phone is open, by cable or WiFi.
    pub fn is_connected(&self) -> bool {
        self.connected().is_some() || self.wifi_name().is_some()
    }

    /// Forget the open phone. A download may hold the lock until its
    /// transfer fails, so the session is dropped off this thread.
    pub fn drop_device(&self) {
        self.set_connected(None);
        self.set_wifi(None);
        let device = self.device.clone();
        std::thread::spawn(move || {
            if let Ok(mut guard) = device.lock() {
                *guard = None;
            }
        });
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
                    phone.drop_device();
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
                            // On WiFi, switch to the cable, unless files are
                            // moving over WiFi right now.
                            if phone.wifi_name().is_some() {
                                let Ok(mut guard) = phone.device.try_lock() else {
                                    return;
                                };
                                *guard = None;
                                drop(guard);
                                phone.set_wifi(None);
                                let _ = app.emit(PHONE_DISCONNECTED, ());
                            }
                            if crate::background::enabled(&app) {
                                crate::background::show_main(&app);
                            }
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
    /// Connected over WiFi rather than USB.
    wifi: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSummary {
    id: u32,
    label: String,
    free_bytes: u64,
    capacity_bytes: u64,
    read_only: bool,
    /// An SD card or USB drive, not the phone's own storage.
    removable: bool,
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
    is_folder: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "scanning" while folders are walked, then "downloading".
    phase: &'static str,
    /// The file being downloaded, or the folder being scanned.
    name: String,
    /// 0-based file number, and how many files there are in all.
    index: usize,
    count: usize,
    /// Bytes of every file in the download, and how many are done.
    done_bytes: u64,
    total_bytes: u64,
}

/// One step of a download, worked out before any file is fetched.
enum Job {
    Folder(PathBuf),
    File {
        handle: u32,
        size: u64,
        dest: PathBuf,
        name: String,
    },
}

/// Run `f` with the open device on a blocking thread.
pub(crate) async fn with_device<T: Send + 'static>(
    phone: &Phone,
    f: impl FnOnce(&mut Device) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let device = phone.device.clone();
    let phone = phone.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = device
            .lock()
            .map_err(|_| "device lock poisoned".to_string())?;
        let dev = guard.as_mut().ok_or("No phone connected.")?;
        let result = f(dev);
        // A USB-level failure usually means the cable came out, and a
        // network one that the phone left; drop the device so the next
        // connect starts fresh.
        if let Err(e) = &result {
            if is_lost(e) {
                *guard = None;
                phone.set_connected(None);
                phone.set_wifi(None);
            }
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

const NO_PHONE: &str =
    "No phone found. Plug it in, unlock it, and set USB mode to \"Transferring files\".";

/// Open the phone: one on a USB cable if there is one, otherwise, with
/// Connect over WiFi on, a paired phone on the network.
#[tauri::command]
pub async fn connect(app: AppHandle, phone: State<'_, Phone>) -> Result<DeviceSummary, String> {
    let device = phone.device.clone();
    let phone = phone.inner().clone();
    let wifi = app.state::<Wifi>().inner().clone();
    let wifi_on = Wifi::enabled(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = device
            .lock()
            .map_err(|_| "device lock poisoned".to_string())?;
        *guard = None; // close any previous session first
        phone.set_connected(None);
        phone.set_wifi(None);

        let found = mtp_core::list_devices().map_err(|e| e.to_string())?;
        if let Some(info) = found.first() {
            let mut dev = info.open().map_err(|e| e.to_string())?;
            let device_info = dev.device_info().map_err(|e| e.to_string())?;
            dev.open_session().map_err(|e| e.to_string())?;
            let mut dev = Device::Usb(dev);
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
            return Ok(DeviceSummary {
                name,
                storages,
                wifi: false,
            });
        }

        if !wifi_on {
            return Err(NO_PHONE.into());
        }
        let identity = wifi.identity(&app)?;
        let mut problem = None;
        for found in wifi.candidates() {
            match AdbDevice::connect(&found.host, found.port, identity.clone()) {
                Ok(adb) => {
                    let name = adb.name.clone();
                    let mut dev = Device::Wifi(Box::new(adb));
                    let storages = storage_summaries(&mut dev)?;
                    *guard = Some(dev);
                    phone.set_wifi(Some(found.fullname));
                    return Ok(DeviceSummary {
                        name,
                        storages,
                        wifi: true,
                    });
                }
                // Someone else's phone, or one paired with another Mac.
                Err(ConnectError::NotPaired) => wifi.reject(&found.fullname),
                Err(ConnectError::Other(m)) => problem = Some(m),
            }
        }
        Err(problem.unwrap_or_else(|| {
            "No phone found. Plug it in, or turn on Wireless debugging on a paired phone.".into()
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn storage_summaries(dev: &mut Device) -> Result<Vec<StorageSummary>, String> {
    Ok(dev
        .storages()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|s| StorageSummary {
            id: s.id,
            label: s.label,
            free_bytes: s.free_bytes,
            capacity_bytes: s.capacity_bytes,
            read_only: s.read_only,
            removable: s.removable,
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
    phone.set_wifi(None);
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
                is_folder: o.is_folder,
                name: o.name,
                size: o.size,
                modified: o.modified,
            })
            .collect();
        entries.sort_by(|a, b| {
            (!a.is_folder, a.name.to_lowercase()).cmp(&(!b.is_folder, b.name.to_lowercase()))
        });
        Ok(entries)
    })
    .await
}

/// Download files and folders into the download folder from settings
/// (Downloads by default). Folders are copied with everything in them,
/// keeping their structure. Emits `download-progress` events and returns
/// the saved top-level paths.
#[tauri::command]
pub async fn download(
    app: AppHandle,
    phone: State<'_, Phone>,
    prefs: State<'_, SettingsState>,
    storage_id: u32,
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
        let cancelled = || cancel.load(Ordering::SeqCst);
        let emit = |progress: Progress| {
            let _ = app.emit("download-progress", progress);
        };

        // 1. Work out every folder and file, so progress covers the whole job.
        let mut jobs = Vec::new();
        let mut saved = Vec::new();
        for item in &items {
            let dest = unique_path(&dir, &item.name, item.is_folder);
            saved.push(dest.clone());
            if item.is_folder {
                jobs.push(Job::Folder(dest.clone()));
                scan(
                    dev,
                    storage_id,
                    item.handle,
                    &dest,
                    &mut jobs,
                    &mut |name, files| {
                        emit(Progress {
                            phase: "scanning",
                            name: name.to_string(),
                            index: 0,
                            count: files,
                            done_bytes: 0,
                            total_bytes: 0,
                        });
                        !cancelled()
                    },
                )?;
            } else {
                jobs.push(Job::File {
                    handle: item.handle,
                    size: item.size,
                    dest,
                    name: item.name.clone(),
                });
            }
        }

        let count = jobs
            .iter()
            .filter(|j| matches!(j, Job::File { .. }))
            .count();
        let total_bytes: u64 = jobs
            .iter()
            .map(|j| match j {
                Job::File { size, .. } => *size,
                Job::Folder(_) => 0,
            })
            .sum();

        // 2. Create the folders and fetch the files, in order.
        let mut done_before = 0u64;
        let mut index = 0usize;
        for job in jobs {
            match job {
                Job::Folder(path) => std::fs::create_dir_all(&path)
                    .map_err(|e| format!("Could not create {}: {e}", path.display()))?,
                Job::File {
                    handle,
                    size,
                    dest,
                    name,
                } => {
                    let file = File::create(&dest)
                        .map_err(|e| format!("Could not create {}: {e}", dest.display()))?;
                    let mut out = BufWriter::with_capacity(1 << 20, file);
                    let mut last_emit = 0u64;
                    emit(Progress {
                        phase: "downloading",
                        name: name.clone(),
                        index,
                        count,
                        done_bytes: done_before,
                        total_bytes,
                    });
                    let result = dev.download(handle, size, &mut out, &mut |done| {
                        // ~100 updates per file is plenty for a progress bar.
                        if done - last_emit >= (size / 100).max(1 << 20) || done == size {
                            last_emit = done;
                            emit(Progress {
                                phase: "downloading",
                                name: name.clone(),
                                index,
                                count,
                                done_bytes: done_before + done,
                                total_bytes,
                            });
                        }
                        !cancelled()
                    });
                    let result = result.and_then(|_| {
                        std::io::Write::flush(&mut out)
                            .map_err(|e| DevError::Failed(format!("could not write file: {e}")))
                    });
                    drop(out);
                    if let Err(e) = result {
                        let _ = std::fs::remove_file(&dest); // no half-written files
                        return Err(match e {
                            DevError::Cancelled if index > 0 => {
                                format!("Download cancelled after {index} of {count} files.")
                            }
                            DevError::Cancelled => "Download cancelled.".to_string(),
                            other => format!("{name}: {other}"),
                        });
                    }
                    done_before += size;
                    index += 1;
                }
            }
        }
        Ok(saved)
    })
    .await
}

/// Add a folder's contents to `jobs`, depth first, mirroring its structure
/// under `dest`. `progress` hears the folder being read and how many files
/// were found so far, and returns `false` to cancel.
fn scan(
    dev: &mut Device,
    storage_id: u32,
    folder: u32,
    dest: &Path,
    jobs: &mut Vec<Job>,
    progress: &mut dyn FnMut(&str, usize) -> bool,
) -> Result<(), String> {
    let files = jobs
        .iter()
        .filter(|j| matches!(j, Job::File { .. }))
        .count();
    let label = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !progress(&label, files) {
        return Err("Download cancelled.".into());
    }
    for child in dev
        .list(storage_id, Some(folder))
        .map_err(|e| e.to_string())?
    {
        let path = dest.join(safe_name(&child.name));
        if child.is_folder {
            jobs.push(Job::Folder(path.clone()));
            scan(dev, storage_id, child.handle, &path, jobs, progress)?;
        } else {
            jobs.push(Job::File {
                handle: child.handle,
                size: child.size,
                dest: path,
                name: child.name,
            });
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteItem {
    handle: u32,
    is_folder: bool,
}

/// Delete files and folders on the phone. A folder goes with everything
/// in it. Stops at the first failure and says how many were deleted.
#[tauri::command]
pub async fn delete_objects(
    phone: State<'_, Phone>,
    storage_id: u32,
    items: Vec<DeleteItem>,
) -> Result<(), String> {
    with_device(&phone, move |dev| {
        for (n, item) in items.iter().enumerate() {
            dev.delete(storage_id, item.handle, item.is_folder)
                .map_err(|e| {
                    if n == 0 {
                        format!("Could not delete: {e}")
                    } else {
                        format!("Deleted {n} of {}, then: {e}", items.len())
                    }
                })?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn cancel_download(phone: State<'_, Phone>) {
    phone.cancel.store(true, Ordering::SeqCst);
}

/// A device file name made safe as one path component: no separators, and
/// never "." or "..", so a hostile name can't escape the download folder.
pub(crate) fn safe_name(name: &str) -> String {
    let name = name.replace(['/', ':', '\\'], "_");
    match name.as_str() {
        "" | "." | ".." => "_".to_string(),
        _ => name,
    }
}

/// `dir/name`, or `dir/name (1).ext` and so on if that already exists.
/// Folders get the counter at the end, since their dots aren't extensions.
pub(crate) fn unique_path(dir: &Path, name: &str, is_folder: bool) -> PathBuf {
    let name = safe_name(name);
    let candidate = dir.join(&name);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !is_folder && !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.clone(), String::new()),
    };
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

pub(crate) fn capitalize(s: &str) -> String {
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
        assert_eq!(unique_path(&dir, "a.jpg", false), dir.join("a.jpg"));
        std::fs::write(dir.join("a.jpg"), b"").unwrap();
        assert_eq!(unique_path(&dir, "a.jpg", false), dir.join("a (1).jpg"));
        std::fs::write(dir.join("a (1).jpg"), b"").unwrap();
        assert_eq!(unique_path(&dir, "a.jpg", false), dir.join("a (2).jpg"));
        assert_eq!(unique_path(&dir, "../x", false), dir.join(".._x"));
        std::fs::create_dir(dir.join("com.example")).unwrap();
        assert_eq!(
            unique_path(&dir, "com.example", true),
            dir.join("com.example (1)")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn safe_name_stays_inside_the_folder() {
        assert_eq!(safe_name(".."), "_");
        assert_eq!(safe_name("."), "_");
        assert_eq!(safe_name(""), "_");
        assert_eq!(safe_name("a/b\\c:d"), "a_b_c_d");
        assert_eq!(safe_name(".thumbnails"), ".thumbnails");
    }

    #[test]
    fn capitalizes_manufacturer() {
        assert_eq!(capitalize("samsung"), "Samsung");
        assert_eq!(capitalize(""), "");
    }
}
