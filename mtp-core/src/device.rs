//! Finding MTP devices on USB and talking to them.

use std::num::NonZeroU8;
use std::time::Duration;

use nusb::descriptors::{language_id::US_ENGLISH, TransferType};
use nusb::transfer::{Buffer, Bulk, Direction, In, Out, TransferError};
use nusb::{Endpoint, ErrorKind, Interface, MaybeFuture};

use crate::codes::{container_type, op, response};
use crate::container::{self, Container, HEADER_LEN};
use crate::error::{Error, Result};
use crate::types::{DeviceInfo, Storage, StorageInfo};

const TIMEOUT: Duration = Duration::from_secs(5);
/// Bytes requested per IN transfer, before rounding to the packet size.
const READ_CHUNK: usize = 256 * 1024;
const STILL_IMAGE_CLASS: u8 = 0x06;
const VENDOR_CLASS: u8 = 0xFF;

/// An MTP-capable USB device that was found but not opened.
#[derive(Debug, Clone)]
pub struct MtpDeviceInfo {
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial_number: Option<String>,
    /// Interface number of the MTP interface.
    pub interface: u8,
    usb: nusb::DeviceInfo,
}

impl MtpDeviceInfo {
    /// Human-readable name, falling back to the USB ids.
    pub fn name(&self) -> String {
        match (&self.manufacturer, &self.product) {
            (Some(m), Some(p)) => format!("{m} {p}"),
            (None, Some(p)) => p.clone(),
            _ => format!("{:04x}:{:04x}", self.vendor_id, self.product_id),
        }
    }

    /// Claim the MTP interface. Fails with [`Error::InterfaceBusy`] if
    /// another process (usually `ptpcamerad` on macOS) holds it.
    pub fn open(&self) -> Result<MtpDevice> {
        let device = self.usb.open().wait()?;
        let interface = device.claim_interface(self.interface).wait().map_err(|e| {
            if e.kind() == ErrorKind::Busy {
                Error::InterfaceBusy
            } else {
                Error::Usb(e)
            }
        })?;

        let desc = interface
            .descriptor()
            .ok_or_else(|| Error::Protocol("MTP interface has no descriptor".into()))?;
        let mut bulk_in = None;
        let mut bulk_out = None;
        for ep in desc.endpoints() {
            if ep.transfer_type() != TransferType::Bulk {
                continue;
            }
            match ep.direction() {
                Direction::In => bulk_in = bulk_in.or(Some(ep.address())),
                Direction::Out => bulk_out = bulk_out.or(Some(ep.address())),
            }
        }
        let (Some(in_addr), Some(out_addr)) = (bulk_in, bulk_out) else {
            return Err(Error::Protocol(
                "MTP interface is missing a bulk endpoint".into(),
            ));
        };

        Ok(MtpDevice {
            ep_in: interface.endpoint::<Bulk, In>(in_addr)?,
            ep_out: interface.endpoint::<Bulk, Out>(out_addr)?,
            _interface: interface,
            next_transaction: 0,
            session_open: false,
        })
    }
}

/// List connected devices that expose an MTP (or PTP) interface.
///
/// Android phones only show up here while USB mode is set to
/// "File transfer" on the phone.
pub fn list_devices() -> Result<Vec<MtpDeviceInfo>> {
    let mut found = Vec::new();
    for info in nusb::list_devices().wait()? {
        let candidate = info.interfaces().any(|i| {
            i.class() == STILL_IMAGE_CLASS
                || (i.class() == VENDOR_CLASS && i.subclass() == VENDOR_CLASS)
        });
        if !candidate {
            continue;
        }
        // Opening a device to read descriptors does not claim it, so this is
        // safe even while ptpcamerad owns the MTP interface.
        let Ok(device) = info.open().wait() else {
            continue;
        };
        if let Some(interface) = find_mtp_interface(&device) {
            found.push(MtpDeviceInfo {
                vendor_id: info.vendor_id(),
                product_id: info.product_id(),
                manufacturer: info.manufacturer_string().map(str::to_owned),
                product: info.product_string().map(str::to_owned),
                serial_number: info.serial_number().map(str::to_owned),
                interface,
                usb: info,
            });
        }
    }
    Ok(found)
}

/// Pick the MTP interface from the active configuration.
///
/// Android exposes MTP as a vendor-specific interface (0xFF/0xFF/0x00) whose
/// string descriptor is "MTP"; in PTP mode, or on some vendors, it uses the
/// Still Image class (0x06/0x01/0x01).
fn find_mtp_interface(device: &nusb::Device) -> Option<u8> {
    let config = device.active_configuration().ok()?;
    let mut still_image = None;
    for alt in config.interface_alt_settings() {
        if alt.alternate_setting() != 0 {
            continue;
        }
        match (alt.class(), alt.subclass(), alt.protocol()) {
            (STILL_IMAGE_CLASS, 0x01, 0x01) => {
                still_image = still_image.or(Some(alt.interface_number()));
            }
            (VENDOR_CLASS, VENDOR_CLASS, 0x00) => {
                let name = alt
                    .string_index()
                    .and_then(|i| string_descriptor(device, i));
                if name.as_deref().is_some_and(|n| n.contains("MTP")) {
                    return Some(alt.interface_number());
                }
            }
            _ => {}
        }
    }
    still_image
}

fn string_descriptor(device: &nusb::Device, index: NonZeroU8) -> Option<String> {
    device
        .get_string_descriptor(index, US_ENGLISH, Duration::from_secs(1))
        .wait()
        .ok()
}

/// An opened MTP device.
pub struct MtpDevice {
    ep_in: Endpoint<Bulk, In>,
    ep_out: Endpoint<Bulk, Out>,
    _interface: Interface,
    next_transaction: u32,
    session_open: bool,
}

/// Result of one MTP transaction.
pub struct Reply {
    /// Payload of the data phase, if the device sent one.
    pub data: Option<Vec<u8>>,
    pub response: Container,
}

impl MtpDevice {
    /// GetDeviceInfo works with or without a session.
    pub fn device_info(&mut self) -> Result<DeviceInfo> {
        let data = self.request_data(op::GET_DEVICE_INFO, &[])?;
        DeviceInfo::parse(&data)
    }

    /// Open session 1. A stale session left by a previous run is accepted.
    pub fn open_session(&mut self) -> Result<()> {
        // OpenSession is defined to use transaction id 0; ids restart after.
        self.next_transaction = 0;
        let reply = self.transaction(op::OPEN_SESSION, &[1])?;
        match reply.response.code {
            response::OK | response::SESSION_ALREADY_OPEN => {
                self.session_open = true;
                self.next_transaction = 1;
                Ok(())
            }
            code => Err(Error::Response {
                op: op::OPEN_SESSION,
                code,
            }),
        }
    }

    pub fn close_session(&mut self) -> Result<()> {
        if !self.session_open {
            return Ok(());
        }
        self.session_open = false;
        let reply = self.transaction(op::CLOSE_SESSION, &[])?;
        check(op::CLOSE_SESSION, &reply)
    }

    pub fn storage_ids(&mut self) -> Result<Vec<u32>> {
        let data = self.request_data(op::GET_STORAGE_IDS, &[])?;
        container::Reader::new(&data).u32_array()
    }

    pub fn storage_info(&mut self, storage_id: u32) -> Result<StorageInfo> {
        let data = self.request_data(op::GET_STORAGE_INFO, &[storage_id])?;
        StorageInfo::parse(&data)
    }

    /// All storages with their info. Empty while the phone is locked.
    pub fn storages(&mut self) -> Result<Vec<Storage>> {
        self.storage_ids()?
            .into_iter()
            .map(|id| {
                Ok(Storage {
                    id,
                    info: self.storage_info(id)?,
                })
            })
            .collect()
    }

    /// Run an operation that is expected to return data, and require OK.
    fn request_data(&mut self, op: u16, params: &[u32]) -> Result<Vec<u8>> {
        let reply = self.transaction(op, params)?;
        check(op, &reply)?;
        reply
            .data
            .ok_or_else(|| Error::Protocol(format!("operation 0x{op:04X} returned no data")))
    }

    /// Send a command and read the optional data phase and the response.
    pub fn transaction(&mut self, op: u16, params: &[u32]) -> Result<Reply> {
        let tid = self.next_transaction;
        self.next_transaction = self.next_transaction.wrapping_add(1);

        let command = container::encode(container_type::COMMAND, op, tid, params);
        self.ep_out
            .transfer_blocking(Buffer::from(command), TIMEOUT)
            .into_result()
            .map_err(transfer_error)?;

        let mut data = None;
        loop {
            let c = Container::parse(&self.read_container()?)?;
            if c.transaction_id != tid {
                return Err(Error::Protocol(format!(
                    "expected transaction {tid}, device answered {}",
                    c.transaction_id
                )));
            }
            match c.kind {
                container_type::DATA => data = Some(c.payload),
                container_type::RESPONSE => return Ok(Reply { data, response: c }),
                other => {
                    return Err(Error::Protocol(format!(
                        "unexpected container type {other} on bulk-in"
                    )))
                }
            }
        }
    }

    /// Read one whole container from bulk-in, across as many USB transfers
    /// as it takes. A container whose length is a multiple of the packet
    /// size is followed by a zero-length packet, which shows up as an empty
    /// transfer before the next container and is skipped.
    fn read_container(&mut self) -> Result<Vec<u8>> {
        let mps = self.ep_in.max_packet_size().max(1);
        let chunk = (READ_CHUNK / mps).max(1) * mps;
        let mut buf: Vec<u8> = Vec::new();
        loop {
            let got = self
                .ep_in
                .transfer_blocking(Buffer::new(chunk), TIMEOUT)
                .into_result()
                .map_err(transfer_error)?
                .into_vec();
            if got.is_empty() && buf.is_empty() {
                continue;
            }
            let short = got.len() < chunk;
            buf.extend_from_slice(&got);

            if buf.len() >= HEADER_LEN {
                let want = u32::from_le_bytes(buf[0..4].try_into().unwrap()) as usize;
                // TODO: 0xFFFFFFFF means "larger than 4 GiB"; read until a
                // short packet instead. Needed for big video files.
                if buf.len() >= want {
                    buf.truncate(want);
                    return Ok(buf);
                }
            }
            if short {
                return Err(Error::Protocol(format!(
                    "container ended after {} bytes, before its declared length",
                    buf.len()
                )));
            }
        }
    }
}

impl Drop for MtpDevice {
    fn drop(&mut self) {
        let _ = self.close_session();
    }
}

fn check(op: u16, reply: &Reply) -> Result<()> {
    match reply.response.code {
        response::OK => Ok(()),
        code => Err(Error::Response { op, code }),
    }
}

fn transfer_error(e: TransferError) -> Error {
    match e {
        TransferError::Cancelled => Error::Timeout,
        other => Error::Transfer(other),
    }
}
