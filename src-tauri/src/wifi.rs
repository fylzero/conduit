//! Connect over WiFi: find paired phones on the network and pair new ones,
//! through Android's wireless debugging (Android 11+).
//!
//! With the setting on, Conduit browses Bonjour for the service a phone
//! advertises while Wireless debugging is on, and tells the page when one
//! appears or goes away, as the USB watcher does for cables. A phone only
//! opens once it trusts this Mac's key, which pairing gives it, either by
//! scanning a QR code Conduit shows or by typing the phone's six-digit code.
//!
//! The key is Conduit's own, kept in the app data folder, separate from
//! the Android SDK's ~/.android/adbkey.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use libadb::keys::rsa::rand_core::{OsRng, RngCore};
use libadb::keys::{store, KeyName};
use libadb::pairing::{pair, PairingError};
use libadb::transport::runtime::{Runtime, Tokio};
use libadb::transport::tls::MaybeTls;
use libadb::{TlsClientConfig, TlsIdentity};
use mdns_sd::{ServiceDaemon, ServiceEvent};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::adb::Identity;
use crate::phone::{Phone, PHONE_CONNECTED, PHONE_DISCONNECTED};
use crate::settings::{Settings, SettingsState};

/// Advertised by a phone while Wireless debugging is on.
const CONNECT_SERVICE: &str = "_adb-tls-connect._tcp.local.";
/// Advertised while its pairing screen is open.
const PAIRING_SERVICE: &str = "_adb-tls-pairing._tcp.local.";
/// Emitted when QR pairing finishes, well or badly.
const PAIRED: &str = "wifi-paired";
/// How long the QR code stays good.
const QR_LIFETIME: Duration = Duration::from_secs(5 * 60);
/// The name the phone lists this Mac under in its paired devices.
const KEY_NAME: &str = "Conduit";

/// A phone seen on the network.
#[derive(Clone)]
pub struct Found {
    /// The Bonjour name, which stays the same while it is advertised.
    pub fullname: String,
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Default)]
pub struct Wifi(Arc<Inner>);

#[derive(Default)]
struct Inner {
    daemon: Mutex<Option<ServiceDaemon>>,
    browsing: AtomicBool,
    phones: Mutex<HashMap<String, Found>>,
    /// Phones that refused this Mac's key, skipped until they re-advertise
    /// or a pairing succeeds.
    rejected: Mutex<HashSet<String>>,
    identity: Mutex<Option<Arc<Identity>>>,
    /// Bumped to stop a QR pairing that's waiting.
    pairing: AtomicU64,
}

impl Wifi {
    fn daemon(&self) -> Result<ServiceDaemon, String> {
        let mut guard = self.0.daemon.lock().unwrap();
        if guard.is_none() {
            *guard = Some(
                ServiceDaemon::new()
                    .map_err(|e| format!("Could not look for phones on the network: {e}"))?,
            );
        }
        Ok(guard.clone().unwrap())
    }

    /// This Mac's key, made on first use.
    pub fn identity(&self, app: &AppHandle) -> Result<Arc<Identity>, String> {
        let mut guard = self.0.identity.lock().unwrap();
        if let Some(id) = guard.as_ref() {
            return Ok(id.clone());
        }
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|e| format!("Could not find the app data folder: {e}"))?
            .join("adb");
        let name = KeyName::new(KEY_NAME).map_err(|e| format!("{e:?}"))?;
        let key = store::load_or_generate(&dir, &mut OsRng, name)
            .map_err(|e| format!("Could not set up this Mac's WiFi key: {e}"))?;
        let tls = TlsIdentity::from_key(&key, &mut OsRng)
            .map_err(|e| format!("{e:?}"))
            .and_then(|id| TlsClientConfig::adb(&id).map_err(|e| format!("{e:?}")))
            .map_err(|e| format!("Could not set up this Mac's WiFi key: {e}"))?;
        let id = Arc::new(Identity {
            key: tokio::sync::Mutex::new(key),
            tls,
        });
        *guard = Some(id.clone());
        Ok(id)
    }

    /// Phones on the network worth trying, newest knowledge first.
    pub fn candidates(&self) -> Vec<Found> {
        let rejected = self.0.rejected.lock().unwrap();
        self.0
            .phones
            .lock()
            .unwrap()
            .values()
            .filter(|f| !rejected.contains(&f.fullname))
            .cloned()
            .collect()
    }

    pub fn reject(&self, fullname: &str) {
        self.0.rejected.lock().unwrap().insert(fullname.to_string());
    }

    pub fn enabled(app: &AppHandle) -> bool {
        app.state::<SettingsState>()
            .0
            .lock()
            .map(|s| s.connect_over_wifi)
            .unwrap_or(false)
    }
}

/// Start or stop looking for phones to match `settings`. Called at launch
/// and whenever settings are saved.
pub fn apply(app: &AppHandle, settings: &Settings) {
    let wifi = app.state::<Wifi>().inner().clone();
    if settings.connect_over_wifi {
        if let Err(e) = start(app.clone(), wifi) {
            eprintln!("{e}");
        }
    } else {
        stop(app, &wifi);
    }
}

fn start(app: AppHandle, wifi: Wifi) -> Result<(), String> {
    if wifi.0.browsing.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let events = wifi.daemon()?.browse(CONNECT_SERVICE).map_err(|e| {
        wifi.0.browsing.store(false, Ordering::SeqCst);
        format!("Could not look for phones on the network: {e}")
    })?;
    std::thread::spawn(move || {
        while let Ok(event) = events.recv() {
            let phone = app.state::<Phone>().inner().clone();
            match event {
                ServiceEvent::ServiceResolved(info) => {
                    let Some(ip) = info.get_addresses_v4().into_iter().next() else {
                        continue;
                    };
                    let fullname = info.get_fullname().to_string();
                    wifi.0.rejected.lock().unwrap().remove(&fullname);
                    wifi.0.phones.lock().unwrap().insert(
                        fullname.clone(),
                        Found {
                            fullname,
                            host: ip.to_string(),
                            port: info.get_port(),
                        },
                    );
                    if !phone.is_connected() {
                        let _ = app.emit(PHONE_CONNECTED, ());
                    }
                }
                ServiceEvent::ServiceRemoved(_, fullname) => {
                    wifi.0.phones.lock().unwrap().remove(&fullname);
                    if phone.wifi_name().as_deref() == Some(fullname.as_str()) {
                        phone.drop_device();
                        let _ = app.emit(PHONE_DISCONNECTED, ());
                    }
                }
                ServiceEvent::SearchStopped(_) => break,
                _ => {}
            }
        }
    });
    Ok(())
}

fn stop(app: &AppHandle, wifi: &Wifi) {
    if !wifi.0.browsing.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Ok(daemon) = wifi.daemon() {
        let _ = daemon.stop_browse(CONNECT_SERVICE);
    }
    wifi.0.phones.lock().unwrap().clear();
    let phone = app.state::<Phone>().inner().clone();
    if phone.wifi_name().is_some() {
        phone.drop_device();
        let _ = app.emit(PHONE_DISCONNECTED, ());
    }
}

/// Pair with the phone's pairing service at `host:port`.
fn pair_with(identity: &Identity, host: &str, port: u16, password: &str) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async {
        let attempt = async {
            let socket = Tokio::connect_tcp(host, port)
                .await
                .map_err(|e| format!("Could not reach the phone: {e}"))?;
            let mut transport = MaybeTls::plain(socket);
            let key = identity.key.lock().await;
            pair(&mut transport, &identity.tls, &key, password, &mut OsRng)
                .await
                .map(|_| ())
                .map_err(|e| match e {
                    PairingError::WrongCode => {
                        "That code didn't match. Check the six digits on the phone and try again."
                            .to_string()
                    }
                    other => format!("Pairing didn't go through: {other}"),
                })
        };
        tokio::time::timeout(Duration::from_secs(15), attempt)
            .await
            .unwrap_or_else(|_| Err("The phone didn't answer.".into()))
    })
}

/// After pairing, try the phones again: the one just paired now accepts us.
fn paired(app: &AppHandle, wifi: &Wifi) {
    wifi.0.rejected.lock().unwrap().clear();
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(600));
        if !app.state::<Phone>().is_connected() {
            let _ = app.emit(PHONE_CONNECTED, ());
        }
    });
}

fn random_text(len: usize) -> String {
    const CHARS: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = vec![0u8; len];
    OsRng.fill_bytes(&mut bytes);
    bytes
        .iter()
        .map(|b| CHARS[*b as usize % CHARS.len()] as char)
        .collect()
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct PairOutcome {
    ok: bool,
    message: String,
}

/// Show a QR code for the phone's "Pair device with QR code". Once the
/// phone scans it, it advertises a pairing service under the name in the
/// code; Conduit finds that and pairs with the password in it. The result
/// arrives as a `wifi-paired` event. Returns the code as SVG.
#[tauri::command]
pub fn wifi_pair_qr(app: AppHandle, wifi: State<'_, Wifi>) -> Result<String, String> {
    let identity = wifi.identity(&app)?;
    let generation = wifi.0.pairing.fetch_add(1, Ordering::SeqCst) + 1;
    let name = format!("conduit-{}", random_text(6));
    let password = random_text(10);
    let code = qrcode::QrCode::new(format!("WIFI:T:ADB;S:{name};P:{password};;"))
        .map_err(|e| e.to_string())?;
    let svg = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(220, 220)
        .quiet_zone(true)
        .build();

    let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
    let events = daemon.browse(PAIRING_SERVICE).map_err(|e| e.to_string())?;
    let wifi = wifi.inner().clone();
    std::thread::spawn(move || {
        let deadline = Instant::now() + QR_LIFETIME;
        let prefix = format!("{name}.");
        while wifi.0.pairing.load(Ordering::SeqCst) == generation && Instant::now() < deadline {
            let Ok(event) = events.recv_timeout(Duration::from_millis(500)) else {
                continue;
            };
            let ServiceEvent::ServiceResolved(info) = event else {
                continue;
            };
            if !info.get_fullname().starts_with(&prefix) {
                continue;
            }
            let Some(ip) = info.get_addresses_v4().into_iter().next() else {
                continue;
            };
            let result = pair_with(&identity, &ip.to_string(), info.get_port(), &password);
            if result.is_ok() {
                paired(&app, &wifi);
            }
            let _ = app.emit(
                PAIRED,
                PairOutcome {
                    ok: result.is_ok(),
                    message: result.err().unwrap_or_default(),
                },
            );
            break;
        }
        let _ = daemon.shutdown();
    });
    Ok(svg)
}

/// Stop waiting for a QR code to be scanned.
#[tauri::command]
pub fn wifi_pair_cancel(wifi: State<'_, Wifi>) {
    wifi.0.pairing.fetch_add(1, Ordering::SeqCst);
}

/// Pair with the six-digit code from the phone's "Pair device with pairing
/// code" screen. The address on that screen isn't needed: the phone
/// advertises it while the screen is open.
#[tauri::command]
pub async fn wifi_pair_code(
    app: AppHandle,
    wifi: State<'_, Wifi>,
    code: String,
) -> Result<(), String> {
    let code = code.trim().to_string();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err("The pairing code is the six digits on the phone's screen.".into());
    }
    let wifi = wifi.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let identity = wifi.identity(&app)?;
        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        let events = daemon.browse(PAIRING_SERVICE).map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut found = None;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match events.recv_timeout(left) {
                Ok(ServiceEvent::ServiceResolved(info)) => {
                    if let Some(ip) = info.get_addresses_v4().into_iter().next() {
                        found = Some((ip.to_string(), info.get_port()));
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let _ = daemon.shutdown();
        let (host, port) = found.ok_or(
            "Couldn't find the phone. Keep its \"Pair device with pairing code\" screen open, \
             on the same WiFi network as this Mac.",
        )?;
        pair_with(&identity, &host, port, &code)?;
        paired(&app, &wifi);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
