//! A phone over WiFi, through Android's wireless debugging (ADB over TLS,
//! Android 11+). Files are read with ADB's sync service, and deleted and
//! measured with its shell.
//!
//! ADB works in paths where the rest of Conduit works in MTP-style numbers,
//! so each path is given a handle the first time it is listed. The
//! storages are the phone's own (/storage/emulated/0) and any SD card
//! under /storage.
//!
//! Calls block: each one runs on this device's own small tokio runtime, and
//! the commands already call in from a blocking thread.

use std::collections::HashMap;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use libadb::sync::{self, SyncError};
use libadb::transport::runtime::{Runtime, Tokio};
use libadb::transport::tls::MaybeTls;
use libadb::{AdbKey, Connection, ConnectionConfig, Feature, HostBanner, TlsClientConfig};

use crate::device::{DevError, Item, StorageEntry};

/// In every error that means the WiFi connection is gone.
pub const LOST: &str = "lost the WiFi connection to the phone";

/// Longest wait for the phone to answer before the connection counts as lost.
const IDLE: Duration = Duration::from_secs(15);
/// What the phone is told this end can do.
const FEATURES: &[Feature] = &[
    Feature::ShellV2,
    Feature::StatV2,
    Feature::LsV2,
    Feature::SendrecvV2,
];
const INTERNAL: &str = "/storage/emulated/0";

type Conn = Connection<MaybeTls<<Tokio as Runtime>::Tcp>>;

/// This Mac's ADB key, and the TLS setup made from it.
pub struct Identity {
    pub key: tokio::sync::Mutex<AdbKey>,
    pub tls: TlsClientConfig,
}

/// Why a connection attempt failed.
pub enum ConnectError {
    /// The phone doesn't know this Mac's key: it needs pairing.
    NotPaired,
    Other(String),
}

struct Root {
    path: String,
}

pub struct AdbDevice {
    rt: tokio::runtime::Runtime,
    identity: Arc<Identity>,
    host: String,
    port: u16,
    /// Dropped when a transfer stops half way or the link fails, and made
    /// again on the next call.
    conn: Option<Conn>,
    buf: Vec<u8>,
    roots: Vec<Root>,
    /// Handle n is `paths[n - 1]`.
    paths: Vec<String>,
    handles: HashMap<String, u32>,
    /// Like "Samsung SM-S928U".
    pub name: String,
}

/// What can go wrong inside one call.
enum Step<E> {
    Adb(libadb::Error<E>),
    Write(std::io::Error),
    Cancelled,
    Timeout,
}

impl<E> From<libadb::Error<E>> for Step<E> {
    fn from(e: libadb::Error<E>) -> Self {
        Step::Adb(e)
    }
}

async fn open(host: &str, port: u16, identity: &Identity) -> Result<Conn, ConnectError> {
    let attempt = async {
        let socket = Tokio::connect_tcp(host, port)
            .await
            .map_err(|e| ConnectError::Other(format!("Could not reach the phone: {e}")))?;
        let mut key = identity.key.lock().await;
        Connection::connect_tls(
            MaybeTls::plain(socket),
            &mut *key,
            HostBanner::Features(FEATURES),
            ConnectionConfig::new(),
            &identity.tls,
        )
        .await
        .map_err(|e| match e {
            libadb::Error::Auth(
                libadb::error::AuthError::TlsKeyNotTrusted
                | libadb::error::AuthError::TlsClosedBeforeConnect,
            ) => ConnectError::NotPaired,
            other => ConnectError::Other(format!("Could not connect to the phone: {other:?}")),
        })
    };
    tokio::time::timeout(Duration::from_secs(8), attempt)
        .await
        .unwrap_or_else(|_| Err(ConnectError::Other("The phone didn't answer.".into())))
}

impl AdbDevice {
    pub fn connect(host: &str, port: u16, identity: Arc<Identity>) -> Result<Self, ConnectError> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| ConnectError::Other(e.to_string()))?;
        let conn = rt.block_on(open(host, port, &identity))?;
        let mut dev = AdbDevice {
            rt,
            identity,
            host: host.to_string(),
            port,
            conn: Some(conn),
            buf: vec![0; 66_000],
            roots: Vec::new(),
            paths: Vec::new(),
            handles: HashMap::new(),
            name: String::new(),
        };
        let props = dev
            .shell("getprop ro.product.manufacturer; getprop ro.product.model")
            .map_err(|e| ConnectError::Other(e.to_string()))?;
        let mut lines = props.lines().map(str::trim);
        let maker = crate::phone::capitalize(lines.next().unwrap_or(""));
        let model = lines.next().unwrap_or("Android phone");
        dev.name = format!("{maker} {model}").trim().to_string();
        Ok(dev)
    }

    /// The open connection, reconnecting if the last one was dropped.
    fn conn(&mut self) -> Result<(), DevError> {
        if self.conn.is_none() {
            let conn = self
                .rt
                .block_on(open(&self.host, self.port, &self.identity))
                .map_err(|e| match e {
                    ConnectError::NotPaired => {
                        DevError::Lost(format!("{LOST}: it no longer accepts this Mac"))
                    }
                    ConnectError::Other(m) => DevError::Lost(format!("{LOST}: {m}")),
                })?;
            self.conn = Some(conn);
        }
        Ok(())
    }

    /// Turn a failed step into an error, dropping the connection if it
    /// can't be trusted any more.
    fn fail<E: std::fmt::Debug>(&mut self, step: Step<E>) -> DevError {
        match step {
            // The phone answered: this one thing failed, the link is fine.
            Step::Adb(libadb::Error::Sync(SyncError::Failed(msg))) => {
                DevError::Failed(String::from_utf8_lossy(&msg).into_owned())
            }
            Step::Adb(libadb::Error::Sync(e)) => {
                self.conn = None;
                DevError::Failed(e.to_string())
            }
            Step::Write(e) => {
                self.conn = None;
                DevError::Failed(format!("could not write file: {e}"))
            }
            Step::Cancelled => {
                self.conn = None;
                DevError::Cancelled
            }
            Step::Timeout => {
                self.conn = None;
                DevError::Lost(format!("{LOST}: the phone stopped answering"))
            }
            Step::Adb(e) => {
                self.conn = None;
                DevError::Lost(format!("{LOST} ({e:?})"))
            }
        }
    }

    /// Run a shell command; its output, or stderr if it fails.
    fn shell(&mut self, command: &str) -> Result<String, DevError> {
        self.conn()?;
        let Self { rt, conn, buf, .. } = self;
        let conn = conn.as_mut().unwrap();
        let result = rt.block_on(async {
            match tokio::time::timeout(IDLE, libadb::shell::v2::exec(conn, command, buf)).await {
                Ok(r) => r.map_err(Step::Adb),
                Err(_) => Err(Step::Timeout),
            }
        });
        let out = result.map_err(|e| self.fail(e))?;
        if out.exit_code != 0 {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(DevError::Failed(if err.is_empty() {
                format!("the phone's shell exited with {}", out.exit_code)
            } else {
                err
            }));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn handle(&mut self, path: String) -> u32 {
        if let Some(&h) = self.handles.get(&path) {
            return h;
        }
        self.paths.push(path.clone());
        let h = self.paths.len() as u32;
        self.handles.insert(path, h);
        h
    }

    fn path(&self, handle: u32) -> Result<String, DevError> {
        handle
            .checked_sub(1)
            .and_then(|i| self.paths.get(i as usize))
            .cloned()
            .ok_or_else(|| DevError::Failed("that file is no longer known; reload".into()))
    }

    /// The phone's own storage and any SD cards, with their sizes.
    pub fn storages(&mut self) -> Result<Vec<StorageEntry>, DevError> {
        // stat -f: block size, total blocks, blocks free to apps.
        let script = "for d in /storage/emulated/0 /storage/*; do \
             case $d in /storage/emulated|/storage/self) continue;; esac; \
             [ -d \"$d\" ] && echo \"$(stat -f -c '%S %b %a' \"$d\") $d\"; \
             done";
        let out = self.shell(script)?;
        let mut roots = Vec::new();
        let mut storages = Vec::new();
        let mut cards = 0;
        for line in out.lines() {
            let mut parts = line.splitn(4, ' ');
            let (Some(bsize), Some(blocks), Some(avail), Some(path)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let (Ok(bsize), Ok(blocks), Ok(avail)) = (
                bsize.parse::<u64>(),
                blocks.parse::<u64>(),
                avail.parse::<u64>(),
            ) else {
                continue;
            };
            let removable = path != INTERNAL;
            let label = if !removable {
                "Internal storage".to_string()
            } else {
                cards += 1;
                if cards == 1 {
                    "SD card".to_string()
                } else {
                    format!("SD card {cards}")
                }
            };
            storages.push(StorageEntry {
                id: roots.len() as u32 + 1,
                label,
                free_bytes: avail * bsize,
                capacity_bytes: blocks * bsize,
                read_only: false,
                removable,
            });
            roots.push(Root {
                path: path.to_string(),
            });
        }
        self.roots = roots;
        Ok(storages)
    }

    fn root(&self, storage_id: u32) -> Result<&Root, DevError> {
        storage_id
            .checked_sub(1)
            .and_then(|i| self.roots.get(i as usize))
            .ok_or_else(|| DevError::Failed("that storage is gone; reconnect the phone".into()))
    }

    pub fn list(&mut self, storage_id: u32, parent: Option<u32>) -> Result<Vec<Item>, DevError> {
        if self.roots.is_empty() {
            self.storages()?;
        }
        let dir = match parent {
            Some(h) => self.path(h)?,
            None => self.root(storage_id)?.path.clone(),
        };
        self.conn()?;
        let Self { rt, conn, buf, .. } = self;
        let conn = conn.as_mut().unwrap();
        let result = rt.block_on(async {
            let work = async {
                let mut session = sync::open(conn, buf).await?;
                let entries = session.list_v2(&dir).await?;
                session.quit().await?;
                Ok::<_, libadb::Error<_>>(entries)
            };
            match tokio::time::timeout(IDLE, work).await {
                Ok(r) => r.map_err(Step::Adb),
                Err(_) => Err(Step::Timeout),
            }
        });
        let entries = result.map_err(|e| self.fail(e))?;

        const S_IFMT: u32 = 0o170000;
        const S_IFDIR: u32 = 0o040000;
        const S_IFREG: u32 = 0o100000;
        let mut items = Vec::new();
        for entry in entries {
            let name = String::from_utf8_lossy(&entry.name).into_owned();
            if name == "." || name == ".." || name.is_empty() || entry.stat.error != 0 {
                continue;
            }
            let kind = entry.stat.mode.0 & S_IFMT;
            if kind != S_IFDIR && kind != S_IFREG {
                continue; // links, sockets and the like aren't files to copy
            }
            let handle = self.handle(format!("{}/{name}", dir.trim_end_matches('/')));
            items.push(Item {
                handle,
                name,
                is_folder: kind == S_IFDIR,
                size: if kind == S_IFDIR { 0 } else { entry.stat.size },
                modified: local_date(entry.stat.mtime),
            });
        }
        Ok(items)
    }

    pub fn download(
        &mut self,
        handle: u32,
        _size: u64,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<(), DevError> {
        let path = self.path(handle)?;
        self.conn()?;
        let Self { rt, conn, buf, .. } = self;
        let conn = conn.as_mut().unwrap();
        let result = rt.block_on(async {
            let mut session = sync::open(conn, buf).await?;
            session.recv_start(&path).await?;
            let mut done = 0u64;
            loop {
                let chunk = match tokio::time::timeout(IDLE, session.recv_next()).await {
                    Err(_) => return Err(Step::Timeout),
                    Ok(chunk) => chunk?,
                };
                let Some(chunk) = chunk else { break };
                out.write_all(chunk).map_err(Step::Write)?;
                done += chunk.len() as u64;
                if !progress(done) {
                    return Err(Step::Cancelled);
                }
            }
            session.quit().await?;
            Ok(())
        });
        result.map_err(|e| self.fail(e))
    }

    /// Delete a file, or a folder with everything in it.
    pub fn delete(&mut self, handle: u32) -> Result<(), DevError> {
        let path = self.path(handle)?;
        // Only ever inside a storage, never a storage itself.
        let inside = self
            .roots
            .iter()
            .any(|r| path.starts_with(&format!("{}/", r.path)));
        if !inside || path.split('/').any(|p| p == ".." || p == ".") {
            return Err(DevError::Failed(format!("won't delete {path}")));
        }
        self.shell(&format!("rm -rf -- {}", quote(&path)))?;
        if let Some(h) = self.handles.remove(&path) {
            // Keep the slot so later handles keep their numbers.
            self.paths[h as usize - 1] = String::new();
        }
        Ok(())
    }
}

/// Quote a path for the phone's shell.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// A Unix time as "YYYYMMDDThhmmss" in the Mac's time zone, the way MTP
/// dates come, so the page formats both alike.
fn local_date(secs: i64) -> String {
    #[cfg(unix)]
    {
        let t = secs as libc::time_t;
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        // SAFETY: t and tm are valid for the call; localtime_r is reentrant.
        if !unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
            return format!(
                "{:04}{:02}{:02}T{:02}{:02}{:02}",
                tm.tm_year + 1900,
                tm.tm_mon + 1,
                tm.tm_mday,
                tm.tm_hour,
                tm.tm_min,
                tm.tm_sec
            );
        }
    }
    let _ = secs;
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_for_the_shell() {
        assert_eq!(quote("/sdcard/a b"), "'/sdcard/a b'");
        assert_eq!(quote("it's"), r"'it'\''s'");
    }

    #[test]
    fn dates_look_like_mtp() {
        let d = local_date(1_700_000_000);
        assert_eq!(d.len(), 15);
        assert_eq!(&d[8..9], "T");
    }
}
