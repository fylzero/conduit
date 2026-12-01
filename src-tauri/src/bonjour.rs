//! Find services on the local network through macOS's own Bonjour
//! (mDNSResponder, via the dns_sd API in libSystem).
//!
//! The system daemon does the multicast work, so Conduit never opens a
//! listening socket of its own. That keeps the App Store edition on the
//! sandbox's outgoing-only `network.client` entitlement; a library that
//! speaks mDNS itself has to bind UDP port 5353, which needs
//! `network.server`.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::net::Ipv4Addr;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

type DNSServiceRef = *mut c_void;
type DNSServiceFlags = u32;
type DNSServiceErrorType = i32;

const FLAGS_ADD: DNSServiceFlags = 0x2;
const PROTOCOL_IPV4: u32 = 0x01;
const NO_ERROR: DNSServiceErrorType = 0;

type BrowseReply = extern "C" fn(
    DNSServiceRef,
    DNSServiceFlags,
    u32,
    DNSServiceErrorType,
    *const c_char,
    *const c_char,
    *const c_char,
    *mut c_void,
);
type ResolveReply = extern "C" fn(
    DNSServiceRef,
    DNSServiceFlags,
    u32,
    DNSServiceErrorType,
    *const c_char,
    *const c_char,
    u16,
    u16,
    *const u8,
    *mut c_void,
);
type AddrInfoReply = extern "C" fn(
    DNSServiceRef,
    DNSServiceFlags,
    u32,
    DNSServiceErrorType,
    *const c_char,
    *const libc::sockaddr,
    u32,
    *mut c_void,
);

extern "C" {
    fn DNSServiceBrowse(
        sd_ref: *mut DNSServiceRef,
        flags: DNSServiceFlags,
        interface: u32,
        regtype: *const c_char,
        domain: *const c_char,
        callback: BrowseReply,
        context: *mut c_void,
    ) -> DNSServiceErrorType;
    fn DNSServiceResolve(
        sd_ref: *mut DNSServiceRef,
        flags: DNSServiceFlags,
        interface: u32,
        name: *const c_char,
        regtype: *const c_char,
        domain: *const c_char,
        callback: ResolveReply,
        context: *mut c_void,
    ) -> DNSServiceErrorType;
    fn DNSServiceGetAddrInfo(
        sd_ref: *mut DNSServiceRef,
        flags: DNSServiceFlags,
        interface: u32,
        protocol: u32,
        hostname: *const c_char,
        callback: AddrInfoReply,
        context: *mut c_void,
    ) -> DNSServiceErrorType;
    fn DNSServiceRefSockFD(sd_ref: DNSServiceRef) -> c_int;
    fn DNSServiceProcessResult(sd_ref: DNSServiceRef) -> DNSServiceErrorType;
    fn DNSServiceRefDeallocate(sd_ref: DNSServiceRef);
}

/// Something that happened to a service of the browsed type.
pub enum Event {
    /// A service appeared and was resolved to an IPv4 address.
    Resolved {
        /// `instance._type._tcp.local.`, the same while it's advertised.
        fullname: String,
        ip: Ipv4Addr,
        port: u16,
    },
    /// A service stopped being advertised.
    Removed { fullname: String },
}

/// A running browse. Dropping it stops the browse and closes the channel.
pub struct Browse {
    stop: Arc<AtomicBool>,
}

impl Drop for Browse {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Owns a DNSServiceRef and frees it when dropped.
struct Service(DNSServiceRef);

impl Drop for Service {
    fn drop(&mut self) {
        unsafe { DNSServiceRefDeallocate(self.0) };
    }
}

impl Service {
    /// Wait up to `timeout` for a reply, and hand it to the callback.
    /// Returns `Some(false)` if the daemon reported an error, `None` on timeout.
    fn process(&self, timeout: Duration) -> Option<bool> {
        let mut fd = libc::pollfd {
            fd: unsafe { DNSServiceRefSockFD(self.0) },
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = timeout.as_millis().min(i32::MAX as u128) as c_int;
        if unsafe { libc::poll(&mut fd, 1, ms) } <= 0 {
            return None;
        }
        Some(unsafe { DNSServiceProcessResult(self.0) == NO_ERROR })
    }

    /// Keep processing replies until `done` says so or `timeout` passes.
    fn run_until(&self, timeout: Duration, done: impl Fn() -> bool) {
        let deadline = Instant::now() + timeout;
        while !done() {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return;
            };
            if self.process(left) != Some(true) {
                return;
            }
        }
    }
}

fn text(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}

/// A service seen by the browse callback, resolved afterwards.
struct Seen {
    add: bool,
    interface: u32,
    name: String,
    regtype: String,
    domain: String,
}

extern "C" fn on_browse(
    _: DNSServiceRef,
    flags: DNSServiceFlags,
    interface: u32,
    error: DNSServiceErrorType,
    name: *const c_char,
    regtype: *const c_char,
    domain: *const c_char,
    context: *mut c_void,
) {
    if error != NO_ERROR {
        return;
    }
    let seen = unsafe { &mut *(context as *mut Vec<Seen>) };
    seen.push(Seen {
        add: flags & FLAGS_ADD != 0,
        interface,
        name: text(name),
        regtype: text(regtype),
        domain: text(domain),
    });
}

extern "C" fn on_resolve(
    _: DNSServiceRef,
    _: DNSServiceFlags,
    _: u32,
    error: DNSServiceErrorType,
    _: *const c_char,
    host: *const c_char,
    port: u16,
    _: u16,
    _: *const u8,
    context: *mut c_void,
) {
    if error != NO_ERROR {
        return;
    }
    let out = unsafe { &mut *(context as *mut Option<(String, u16)>) };
    *out = Some((text(host), u16::from_be(port)));
}

extern "C" fn on_addr(
    _: DNSServiceRef,
    _: DNSServiceFlags,
    _: u32,
    error: DNSServiceErrorType,
    _: *const c_char,
    address: *const libc::sockaddr,
    _: u32,
    context: *mut c_void,
) {
    if error != NO_ERROR || address.is_null() {
        return;
    }
    if unsafe { (*address).sa_family } as c_int != libc::AF_INET {
        return;
    }
    let sin = unsafe { &*(address as *const libc::sockaddr_in) };
    let out = unsafe { &mut *(context as *mut Option<Ipv4Addr>) };
    *out = Some(Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)));
}

const RESOLVE_TIMEOUT: Duration = Duration::from_secs(5);

/// Look up the host, port and IPv4 address of one service instance.
fn resolve(seen: &Seen) -> Option<(Ipv4Addr, u16)> {
    let name = CString::new(seen.name.as_str()).ok()?;
    let regtype = CString::new(seen.regtype.as_str()).ok()?;
    let domain = CString::new(seen.domain.as_str()).ok()?;

    let mut target: Option<(String, u16)> = None;
    let mut sd: DNSServiceRef = ptr::null_mut();
    let err = unsafe {
        DNSServiceResolve(
            &mut sd,
            0,
            seen.interface,
            name.as_ptr(),
            regtype.as_ptr(),
            domain.as_ptr(),
            on_resolve,
            &mut target as *mut _ as *mut c_void,
        )
    };
    if err != NO_ERROR {
        return None;
    }
    let service = Service(sd);
    let target_ptr = &target as *const Option<(String, u16)>;
    service.run_until(RESOLVE_TIMEOUT, || unsafe { (*target_ptr).is_some() });
    drop(service);
    let (host, port) = target?;

    let host = CString::new(host).ok()?;
    let mut ip: Option<Ipv4Addr> = None;
    let mut sd: DNSServiceRef = ptr::null_mut();
    let err = unsafe {
        DNSServiceGetAddrInfo(
            &mut sd,
            0,
            seen.interface,
            PROTOCOL_IPV4,
            host.as_ptr(),
            on_addr,
            &mut ip as *mut _ as *mut c_void,
        )
    };
    if err != NO_ERROR {
        return None;
    }
    let service = Service(sd);
    let ip_ptr = &ip as *const Option<Ipv4Addr>;
    service.run_until(RESOLVE_TIMEOUT, || unsafe { (*ip_ptr).is_some() });
    drop(service);
    Some((ip?, port))
}

/// Browse for `service_type` (like `_adb-tls-connect._tcp`) on the local
/// network. Events arrive on the receiver until the `Browse` is dropped.
pub fn browse(service_type: &str) -> Result<(Browse, Receiver<Event>), String> {
    let regtype = CString::new(service_type).map_err(|e| e.to_string())?;
    let domain = CString::new("local.").unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = channel();
    let (ready_tx, ready_rx) = channel::<Result<(), String>>();

    let thread_stop = stop.clone();
    std::thread::spawn(move || {
        // Heap-allocated so its address stays put while the daemon holds it;
        // the callback and this loop take turns on the same thread.
        let seen: *mut Vec<Seen> = Box::into_raw(Box::default());
        let mut sd: DNSServiceRef = ptr::null_mut();
        let err = unsafe {
            DNSServiceBrowse(
                &mut sd,
                0,
                0,
                regtype.as_ptr(),
                domain.as_ptr(),
                on_browse,
                seen as *mut c_void,
            )
        };
        if err != NO_ERROR {
            drop(unsafe { Box::from_raw(seen) });
            let _ = ready_tx.send(Err(format!("Bonjour error {err}")));
            return;
        }
        let _ = ready_tx.send(Ok(()));
        let service = Service(sd);
        while !thread_stop.load(Ordering::SeqCst) {
            if service.process(Duration::from_millis(250)) == Some(false) {
                // mDNSResponder went away (it restarts itself); don't spin.
                std::thread::sleep(Duration::from_secs(1));
            }
            let batch = std::mem::take(unsafe { &mut *seen });
            for s in batch {
                let fullname = format!("{}.{}{}", s.name, s.regtype, s.domain);
                let event = if s.add {
                    match resolve(&s) {
                        Some((ip, port)) => Event::Resolved { fullname, ip, port },
                        None => continue,
                    }
                } else {
                    Event::Removed { fullname }
                };
                if tx.send(event).is_err() {
                    thread_stop.store(true, Ordering::SeqCst);
                    break;
                }
            }
        }
        drop(service);
        drop(unsafe { Box::from_raw(seen) });
    });

    ready_rx
        .recv()
        .map_err(|e| e.to_string())?
        .map(|()| (Browse { stop }, rx))
}
