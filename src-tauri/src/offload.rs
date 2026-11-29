//! Offload: move every file in the folders chosen in Settings from the
//! phone to the download folder, keeping their paths (DCIM/Camera/... on
//! the phone lands in <download folder>/DCIM/Camera/...). Folders stay on
//! the phone; only files are removed, and each one only after its copy on
//! the Mac is complete and the right size.
//!
//! Hidden files and folders (names starting with a dot) are left alone:
//! they're app caches like .thumbnails and Android's .trashed and .pending
//! items, which the phone often won't send or delete anyway. A file that
//! can't be copied or deleted stays on the phone and is reported; it
//! doesn't stop the rest.
//!
//! It runs in two steps so the page can ask first: `plan_offload` reads the
//! folders and checks there is room, and `run_offload` carries out exactly
//! that plan.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use mtp_core::MtpDevice;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::phone::{safe_name, storage_label, unique_path, with_device, Phone};
use crate::settings::{self, SettingsState};

/// Keep this much free on the Mac beyond the files themselves.
const SPACE_MARGIN: u64 = 200 * 1024 * 1024;

/// A file to move, worked out by the plan.
struct PlannedFile {
    handle: u32,
    size: u64,
    /// Where it goes on the Mac.
    dest: PathBuf,
    /// Its path on the phone, for progress and errors.
    phone_path: String,
    /// Already on the Mac at the same size, so only the phone copy goes.
    already_on_mac: bool,
}

/// The plan `run_offload` carries out, kept between the two commands.
struct Planned {
    /// The download folder the files go under.
    dest: PathBuf,
    files: Vec<PlannedFile>,
}

#[derive(Default)]
pub struct OffloadState(Mutex<Option<Planned>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderPlan {
    storage: String,
    path: String,
    /// False if this phone has no such folder.
    found: bool,
    files: usize,
    bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OffloadPlan {
    folders: Vec<FolderPlan>,
    files: usize,
    bytes: u64,
    /// Files already on the Mac at the same size: not copied again, only
    /// removed from the phone.
    already_on_mac: usize,
    /// What will actually be copied.
    bytes_to_copy: u64,
    /// Hidden files and folders left alone, like .thumbnails.
    hidden_skipped: usize,
    dest: String,
    /// Free space where the files go.
    free_bytes: u64,
    enough_space: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "scanning", then "moving".
    phase: &'static str,
    /// The folder being read, or the file being moved (its phone path).
    name: String,
    index: usize,
    count: usize,
    /// Bytes copied so far, of all that need copying.
    done_bytes: u64,
    total_bytes: u64,
    /// Files removed from the phone so far.
    deleted: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OffloadResult {
    /// Files now on the Mac and gone from the phone.
    moved: usize,
    /// Of those, ones that were already on the Mac.
    already_on_mac: usize,
    /// Copied, but the phone wouldn't delete them; still on the phone.
    not_deleted: usize,
    /// Couldn't be copied; still on the phone, nothing deleted.
    failed: usize,
    /// The first thing that went wrong, for the summary.
    problem: Option<String>,
    bytes: u64,
    cancelled: bool,
    dest: String,
}

fn emit(app: &AppHandle, progress: Progress) {
    let _ = app.emit("offload-progress", progress);
}

/// Read the offload folders on the phone, total them up and check the Mac
/// has room. Nothing is copied or deleted.
#[tauri::command]
pub async fn plan_offload(
    app: AppHandle,
    phone: State<'_, Phone>,
    prefs: State<'_, SettingsState>,
    state: State<'_, OffloadState>,
) -> Result<OffloadPlan, String> {
    let current = prefs.0.lock().unwrap().clone();
    if current.offload_folders.is_empty() {
        return Err(
            "No offload folders yet. Right-click a folder and choose Add to Offload.".into(),
        );
    }
    let dest = settings::download_dir(&app, &current)?;
    if !dest.is_dir() {
        return Err(format!(
            "The download folder {} doesn't exist. Choose another in Settings.",
            dest.display()
        ));
    }
    phone.cancel.store(false, Ordering::SeqCst);
    let cancel = phone.cancel.clone();
    let folders = current.offload_folders.clone();
    let dest_for_plan = dest.clone();

    let (plan, files) = with_device(&phone, move |dev| {
        let storages: Vec<(u32, String)> = dev
            .storages()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|s| (s.id, storage_label(&s.info)))
            .collect();

        let mut files = Vec::new();
        let mut seen = HashSet::new();
        let mut hidden = 0usize;
        let mut plans = Vec::new();
        for folder in &folders {
            let start = files.len();
            let found = match storages.iter().find(|(_, label)| *label == folder.storage) {
                Some((storage_id, _)) => match find_folder(dev, *storage_id, &folder.path)? {
                    Some(handle) => {
                        collect(
                            dev,
                            *storage_id,
                            handle,
                            &folder.path,
                            &dest,
                            &mut files,
                            &mut seen,
                            &mut hidden,
                            &mut |name, count| {
                                emit(
                                    &app,
                                    Progress {
                                        phase: "scanning",
                                        name: name.to_string(),
                                        index: 0,
                                        count,
                                        done_bytes: 0,
                                        total_bytes: 0,
                                        deleted: 0,
                                    },
                                );
                                !cancel.load(Ordering::SeqCst)
                            },
                        )?;
                        true
                    }
                    None => false,
                },
                None => false,
            };
            let added = &files[start..];
            plans.push(FolderPlan {
                storage: folder.storage.clone(),
                path: folder.path.clone(),
                found,
                files: added.len(),
                bytes: added.iter().map(|f: &PlannedFile| f.size).sum(),
            });
        }

        let bytes = files.iter().map(|f| f.size).sum();
        let bytes_to_copy = files
            .iter()
            .filter(|f| !f.already_on_mac)
            .map(|f| f.size)
            .sum();
        let free_bytes = free_space(&dest).unwrap_or(u64::MAX);
        let plan = OffloadPlan {
            files: files.len(),
            already_on_mac: files.iter().filter(|f| f.already_on_mac).count(),
            folders: plans,
            bytes,
            bytes_to_copy,
            hidden_skipped: hidden,
            dest: dest.display().to_string(),
            free_bytes,
            enough_space: bytes_to_copy.saturating_add(SPACE_MARGIN) <= free_bytes,
        };
        Ok((plan, files))
    })
    .await?;

    *state.0.lock().unwrap() = Some(Planned {
        dest: dest_for_plan,
        files,
    });
    Ok(plan)
}

/// Carry out the last plan: copy each file, check it, then delete it from
/// the phone. Stops at the first copy that fails; a file the phone won't
/// delete is counted and skipped.
#[tauri::command]
pub async fn run_offload(
    app: AppHandle,
    phone: State<'_, Phone>,
    state: State<'_, OffloadState>,
) -> Result<OffloadResult, String> {
    let Planned { dest, files } = state
        .0
        .lock()
        .unwrap()
        .take()
        .ok_or("Nothing to offload. Start again from the Offload button.")?;
    phone.cancel.store(false, Ordering::SeqCst);
    let cancel = phone.cancel.clone();

    with_device(&phone, move |dev| {
        let count = files.len();
        let total_bytes: u64 = files
            .iter()
            .filter(|f| !f.already_on_mac)
            .map(|f| f.size)
            .sum();
        let mut result = OffloadResult {
            moved: 0,
            already_on_mac: 0,
            not_deleted: 0,
            failed: 0,
            problem: None,
            bytes: 0,
            cancelled: false,
            dest: dest.display().to_string(),
        };
        let mut done_bytes = 0u64;
        let mut deleted = 0usize;

        for (index, file) in files.iter().enumerate() {
            if cancel.load(Ordering::SeqCst) {
                result.cancelled = true;
                break;
            }
            let progress = |done: u64, deleted: usize| Progress {
                phase: "moving",
                name: file.phone_path.clone(),
                index,
                count,
                done_bytes: done,
                total_bytes,
                deleted,
            };
            emit(&app, progress(done_bytes, deleted));

            // 1. Make sure the Mac has it, complete.
            let on_mac = file.already_on_mac && same_size(&file.dest, file.size);
            if !on_mac {
                let target = if file.dest.exists() {
                    // A different file with this name is already there; keep both.
                    let parent = file.dest.parent().unwrap_or(Path::new("."));
                    let name = file.dest.file_name().unwrap_or_default().to_string_lossy();
                    unique_path(parent, &name, false)
                } else {
                    file.dest.clone()
                };
                let mut last_emit = 0u64;
                let copied = copy_file(dev, file.handle, file.size, &target, &mut |done| {
                    if done - last_emit >= (file.size / 100).max(1 << 20) || done == file.size {
                        last_emit = done;
                        emit(&app, progress(done_bytes + done, deleted));
                    }
                    !cancel.load(Ordering::SeqCst)
                });
                match copied {
                    Ok(()) => done_bytes += file.size,
                    Err(e) if e == "cancelled" => {
                        result.cancelled = true;
                        break;
                    }
                    // The phone or cable is gone: nothing else will work.
                    Err(e) if is_fatal(&e) => {
                        return Err(if result.moved == 0 {
                            format!("{}: {e}", file.phone_path)
                        } else {
                            format!(
                                "Moved {} of {count} files, then lost the phone at {}: {e}",
                                result.moved, file.phone_path
                            )
                        });
                    }
                    // This one file won't come: leave it on the phone and go on.
                    Err(e) => {
                        result.failed += 1;
                        result
                            .problem
                            .get_or_insert(format!("{}: {e}", file.phone_path));
                        // Count it as done so the bar still reaches the end.
                        done_bytes += file.size;
                        continue;
                    }
                }
            }

            // 2. Only now remove it from the phone.
            match dev.delete(file.handle) {
                Ok(()) => {
                    deleted += 1;
                    result.moved += 1;
                    result.bytes += file.size;
                    if on_mac {
                        result.already_on_mac += 1;
                    }
                }
                Err(e) => {
                    result.not_deleted += 1;
                    result.problem.get_or_insert(format!(
                        "{} wasn't removed from the phone: {e}",
                        file.phone_path
                    ));
                }
            }
        }
        emit(
            &app,
            Progress {
                phase: "moving",
                name: String::new(),
                index: count,
                count,
                done_bytes,
                total_bytes,
                deleted,
            },
        );
        Ok(result)
    })
    .await
}

/// Forget a plan the user decided not to run.
#[tauri::command]
pub fn discard_offload(state: State<'_, OffloadState>) {
    state.0.lock().unwrap().take();
}

/// Find a folder by its path from the top of a storage.
fn find_folder(dev: &mut MtpDevice, storage_id: u32, path: &str) -> Result<Option<u32>, String> {
    let mut parent = None;
    for part in path.split('/') {
        let entries = dev.list(storage_id, parent).map_err(|e| e.to_string())?;
        match entries
            .into_iter()
            .find(|o| o.info.is_folder() && o.info.filename == part)
        {
            Some(folder) => parent = Some(folder.handle),
            None => return Ok(None),
        }
    }
    Ok(parent)
}

/// Errors that mean the phone or cable went away, as opposed to one file
/// the phone won't hand over.
fn is_fatal(error: &str) -> bool {
    error.starts_with("USB") || error.contains("timed out") || error.contains("No phone connected")
}

/// Every file under a folder, at any depth, leaving out hidden files and
/// folders (counted in `hidden`). A file reached twice (one offload folder
/// inside another) is only planned once.
#[allow(clippy::too_many_arguments)]
fn collect(
    dev: &mut MtpDevice,
    storage_id: u32,
    folder: u32,
    phone_path: &str,
    dest_root: &Path,
    files: &mut Vec<PlannedFile>,
    seen: &mut HashSet<u32>,
    hidden: &mut usize,
    progress: &mut dyn FnMut(&str, usize) -> bool,
) -> Result<(), String> {
    if !progress(phone_path, files.len()) {
        return Err("Offload cancelled.".into());
    }
    for child in dev
        .list(storage_id, Some(folder))
        .map_err(|e| e.to_string())?
    {
        if child.info.filename.starts_with('.') {
            *hidden += 1;
            continue;
        }
        let child_path = format!("{phone_path}/{}", child.info.filename);
        if child.info.is_folder() {
            collect(
                dev,
                storage_id,
                child.handle,
                &child_path,
                dest_root,
                files,
                seen,
                hidden,
                progress,
            )?;
        } else if seen.insert(child.handle) {
            let dest = mac_path(dest_root, &child_path);
            files.push(PlannedFile {
                handle: child.handle,
                size: child.info.size,
                already_on_mac: same_size(&dest, child.info.size),
                dest,
                phone_path: child_path,
            });
        }
    }
    Ok(())
}

/// Where a phone path lands under the download folder, each part made safe.
fn mac_path(root: &Path, phone_path: &str) -> PathBuf {
    phone_path
        .split('/')
        .fold(root.to_path_buf(), |path, part| path.join(safe_name(part)))
}

fn same_size(path: &Path, size: u64) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == size)
}

/// Download to a hidden temporary file beside `target`, check its size,
/// then rename it into place, so a half-copied file never looks finished.
fn copy_file(
    dev: &mut MtpDevice,
    handle: u32,
    size: u64,
    target: &Path,
    progress: &mut dyn FnMut(u64) -> bool,
) -> Result<(), String> {
    let parent = target.parent().ok_or("bad destination")?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let temp = parent.join(format!(".{name}.conduit-part"));

    let outcome = (|| {
        let file =
            File::create(&temp).map_err(|e| format!("Could not create {}: {e}", temp.display()))?;
        let mut out = BufWriter::with_capacity(1 << 20, file);
        dev.download(handle, size, &mut out, progress)
            .map_err(|e| match e {
                mtp_core::Error::Cancelled => "cancelled".to_string(),
                other => other.to_string(),
            })?;
        out.flush()
            .map_err(|e| format!("Could not write {}: {e}", temp.display()))?;
        drop(out);
        let written = fs::metadata(&temp).map(|m| m.len()).unwrap_or(0);
        if written != size {
            return Err(format!(
                "copied {written} of {size} bytes; left on the phone"
            ));
        }
        fs::rename(&temp, target).map_err(|e| format!("Could not save {}: {e}", target.display()))
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&temp);
    }
    outcome
}

/// Free bytes for this user on the volume holding `path`.
#[cfg(unix)]
fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: c_path is a valid NUL-terminated string and stat is a
    // properly sized, writable statvfs.
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    Some(stat.f_bavail as u64 * stat.f_frsize as u64)
}

#[cfg(not(unix))]
fn free_space(_path: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_phone_paths_safely() {
        let root = Path::new("/tmp/Phone Downloads");
        assert_eq!(
            mac_path(root, "DCIM/Camera/IMG_1.jpg"),
            root.join("DCIM").join("Camera").join("IMG_1.jpg")
        );
        assert_eq!(
            mac_path(root, "DCIM/../x"),
            root.join("DCIM").join("_").join("x")
        );
    }

    #[test]
    fn only_lost_connections_stop_an_offload() {
        assert!(is_fatal("USB transfer failed: Disconnected"));
        assert!(is_fatal("the device timed out"));
        assert!(!is_fatal(
            "the phone refused reading the file (GeneralError)"
        ));
        assert!(!is_fatal("copied 10 of 20 bytes; left on the phone"));
    }

    #[test]
    fn free_space_reads_the_volume() {
        assert!(free_space(&std::env::temp_dir()).is_some_and(|n| n > 0));
    }
}
