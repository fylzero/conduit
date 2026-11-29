//! What the App Store edition needs to work inside the App Sandbox
//! (`--features app-store`, see scripts/build-appstore.sh).
//!
//! - Login item: a Launch Agent can't be written from the sandbox, so the
//!   app registers itself with `SMAppService.mainAppService` (macOS 13+). That
//!   login item can't pass `--hidden`, so a start at login is recognised from
//!   the launch Apple event instead.
//! - Download folder: the sandbox only allows a folder picked in the open
//!   panel until Conduit quits. A security-scoped bookmark, saved when the
//!   folder is chosen and opened again at launch, keeps it working. The
//!   Downloads folder itself is covered by an entitlement.

use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::fs;
use std::path::PathBuf;

use objc2::rc::autoreleasepool;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use tauri::{AppHandle, Manager};

#[link(name = "ServiceManagement", kind = "framework")]
extern "C" {}

const BOOKMARKS_FILE: &str = "bookmarks.json";

// NSURLBookmarkCreationWithSecurityScope / NSURLBookmarkResolutionWithSecurityScope
const BOOKMARK_CREATION_SECURITY_SCOPE: usize = 1 << 11;
const BOOKMARK_RESOLUTION_SECURITY_SCOPE: usize = 1 << 10;

// SMAppServiceStatus
const SM_STATUS_ENABLED: isize = 1;
const SM_STATUS_REQUIRES_APPROVAL: isize = 2;

// Four-character codes from the Apple Event Manager.
const K_AE_OPEN_APPLICATION: u32 = u32::from_be_bytes(*b"oapp");
const KEY_AE_PROP_DATA: u32 = u32::from_be_bytes(*b"prdt");
const KEY_AE_LAUNCHED_AS_LOGIN_ITEM: u32 = u32::from_be_bytes(*b"lgit");

/// Turn "open at login" on or off for this app.
pub fn set_login_item(enabled: bool) -> Result<(), String> {
    autoreleasepool(|_| unsafe {
        let service: *mut AnyObject = msg_send![class!(SMAppService), mainAppService];
        if service.is_null() {
            return Err("Could not reach the login item service.".into());
        }
        let status: isize = msg_send![service, status];
        let on = status == SM_STATUS_ENABLED || status == SM_STATUS_REQUIRES_APPROVAL;
        if on == enabled {
            return Ok(());
        }
        let mut error: *mut AnyObject = std::ptr::null_mut();
        let ok: Bool = if enabled {
            msg_send![service, registerAndReturnError: &mut error]
        } else {
            msg_send![service, unregisterAndReturnError: &mut error]
        };
        if ok.as_bool() {
            Ok(())
        } else {
            let verb = if enabled { "turn on" } else { "turn off" };
            Err(format!(
                "Could not {verb} opening at login: {}",
                error_text(error)
            ))
        }
    })
}

/// Whether macOS started this launch as a login item. Must be called while
/// the app finishes launching (Tauri's setup), when the launch event is current.
pub fn launched_as_login_item() -> bool {
    autoreleasepool(|_| unsafe {
        let manager: *mut AnyObject =
            msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        if manager.is_null() {
            return false;
        }
        let event: *mut AnyObject = msg_send![manager, currentAppleEvent];
        if event.is_null() {
            return false;
        }
        let id: u32 = msg_send![event, eventID];
        if id != K_AE_OPEN_APPLICATION {
            return false;
        }
        let param: *mut AnyObject = msg_send![event, paramDescriptorForKeyword: KEY_AE_PROP_DATA];
        if param.is_null() {
            return false;
        }
        let code: u32 = msg_send![param, enumCodeValue];
        code == KEY_AE_LAUNCHED_AS_LOGIN_ITEM
    })
}

/// Save a bookmark for a folder the person just picked, so it can be opened
/// again after Conduit restarts. Does nothing for the default (empty) folder.
pub fn remember_folder(app: &AppHandle, folder: &str) {
    if folder.is_empty() {
        return;
    }
    let mut bookmarks = load_bookmarks(app);
    if bookmarks.contains_key(folder) {
        return;
    }
    match create_bookmark(folder) {
        Ok(data) => {
            bookmarks.insert(folder.to_string(), data);
            save_bookmarks(app, &bookmarks);
        }
        Err(e) => eprintln!("Could not remember access to {folder}: {e}"),
    }
}

/// At launch: reopen the saved download folder through its bookmark.
pub fn restore_folder_access(app: &AppHandle, folder: &str) {
    if folder.is_empty() {
        return;
    }
    let mut bookmarks = load_bookmarks(app);
    let Some(data) = bookmarks.get(folder).cloned() else {
        return;
    };
    match resolve_bookmark(&data) {
        Ok(stale) => {
            // A stale bookmark still worked this time; replace it while access is open.
            if stale {
                if let Ok(fresh) = create_bookmark(folder) {
                    bookmarks.insert(folder.to_string(), fresh);
                    save_bookmarks(app, &bookmarks);
                }
            }
        }
        Err(e) => eprintln!("Could not reopen {folder}: {e}"),
    }
}

fn bookmarks_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join(BOOKMARKS_FILE))
}

fn load_bookmarks(app: &AppHandle) -> HashMap<String, Vec<u8>> {
    bookmarks_path(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_bookmarks(app: &AppHandle, bookmarks: &HashMap<String, Vec<u8>>) {
    let Some(path) = bookmarks_path(app) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(raw) = serde_json::to_string(bookmarks) {
        if let Err(e) = fs::write(&path, raw) {
            eprintln!("Could not write {BOOKMARKS_FILE}: {e}");
        }
    }
}

unsafe fn ns_string(text: &str) -> Result<*mut AnyObject, String> {
    let c = CString::new(text).map_err(|_| "The path has a NUL character.".to_string())?;
    let s: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()];
    if s.is_null() {
        Err("The path is not valid UTF-8.".into())
    } else {
        Ok(s)
    }
}

unsafe fn error_text(error: *mut AnyObject) -> String {
    if error.is_null() {
        return "unknown error".into();
    }
    let description: *mut AnyObject = msg_send![error, localizedDescription];
    if description.is_null() {
        return "unknown error".into();
    }
    let utf8: *const c_char = msg_send![description, UTF8String];
    if utf8.is_null() {
        return "unknown error".into();
    }
    CStr::from_ptr(utf8).to_string_lossy().into_owned()
}

fn create_bookmark(folder: &str) -> Result<Vec<u8>, String> {
    autoreleasepool(|_| unsafe {
        let path = ns_string(folder)?;
        let url: *mut AnyObject =
            msg_send![class!(NSURL), fileURLWithPath: path, isDirectory: Bool::YES];
        if url.is_null() {
            return Err("Not a valid folder path.".into());
        }
        let mut error: *mut AnyObject = std::ptr::null_mut();
        let nil: *mut AnyObject = std::ptr::null_mut();
        let data: *mut AnyObject = msg_send![
            url,
            bookmarkDataWithOptions: BOOKMARK_CREATION_SECURITY_SCOPE,
            includingResourceValuesForKeys: nil,
            relativeToURL: nil,
            error: &mut error
        ];
        if data.is_null() {
            return Err(error_text(error));
        }
        let bytes: *const c_void = msg_send![data, bytes];
        let length: usize = msg_send![data, length];
        if bytes.is_null() || length == 0 {
            return Err("The bookmark was empty.".into());
        }
        Ok(std::slice::from_raw_parts(bytes as *const u8, length).to_vec())
    })
}

/// Resolve a bookmark and start using it. Access stays open until Conduit
/// quits. Returns whether the bookmark should be recreated.
fn resolve_bookmark(bookmark: &[u8]) -> Result<bool, String> {
    autoreleasepool(|_| unsafe {
        let data: *mut AnyObject = msg_send![
            class!(NSData),
            dataWithBytes: bookmark.as_ptr() as *const c_void,
            length: bookmark.len()
        ];
        if data.is_null() {
            return Err("Could not read the saved bookmark.".into());
        }
        let mut stale = Bool::NO;
        let mut error: *mut AnyObject = std::ptr::null_mut();
        let nil: *mut AnyObject = std::ptr::null_mut();
        let url: *mut AnyObject = msg_send![
            class!(NSURL),
            URLByResolvingBookmarkData: data,
            options: BOOKMARK_RESOLUTION_SECURITY_SCOPE,
            relativeToURL: nil,
            bookmarkDataIsStale: &mut stale,
            error: &mut error
        ];
        if url.is_null() {
            return Err(error_text(error));
        }
        let started: Bool = msg_send![url, startAccessingSecurityScopedResource];
        if !started.as_bool() {
            return Err("macOS did not allow access to the folder.".into());
        }
        Ok(stale.as_bool())
    })
}
