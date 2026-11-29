//! Finding MTP devices on USB and talking to them.

use std::io::Write;
use std::num::NonZeroU8;
use std::time::Duration;

use nusb::descriptors::{language_id::US_ENGLISH, TransferType};
use nusb::transfer::{Buffer, Bulk, Direction, In, Out, TransferError};
use nusb::{Endpoint, ErrorKind, Interface, MaybeFuture};

use crate::codes::{container_type, op, prop, response};
use crate::container::{self, Container, HEADER_LEN};
use crate::error::{Error, Result};
use crate::types::{DeviceInfo, Object, ObjectInfo, Storage, StorageInfo};

const TIMEOUT: Duration = Duration::from_secs(5);
/// Bytes requested per IN transfer, before rounding to the packet size.
const READ_CHUNK: usize = 256 * 1024;
/// Bytes per GetPartialObject64 request; also the cancel granularity.
const PARTIAL_CHUNK: u32 = 4 * 1024 * 1024;
/// GetObjectHandles parent meaning "root of the storage".
const ROOT_PARENT: u32 = 0xFFFF_FFFF;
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

    /// Stable id for this USB device while it stays plugged in; matches
    /// [`UsbEvent::Disconnected`].
    pub fn id(&self) -> nusb::DeviceId {
        self.usb.id()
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
            operations: None,
        })
    }
}

/// A USB device was plugged in or unplugged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbEvent {
    /// Some device appeared; call [`list_devices`] to see if it is a phone.
    Connected,
    Disconnected(nusb::DeviceId),
}

/// Block on USB hotplug events, forever. Run it on its own thread.
pub fn watch_usb() -> Result<impl Iterator<Item = UsbEvent>> {
    let watch = nusb::watch_devices()?;
    Ok(
        futures_lite::stream::block_on(watch).map(|event| match event {
            nusb::hotplug::HotplugEvent::Connected(_) => UsbEvent::Connected,
            nusb::hotplug::HotplugEvent::Disconnected(id) => UsbEvent::Disconnected(id),
        }),
    )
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
    /// Cached from GetDeviceInfo the first time it is needed.
    operations: Option<Vec<u16>>,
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
        let info = DeviceInfo::parse(&data)?;
        self.operations = Some(info.operations_supported.clone());
        Ok(info)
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

    /// Object handles directly inside `parent` (`None` = storage root).
    pub fn object_handles(&mut self, storage_id: u32, parent: Option<u32>) -> Result<Vec<u32>> {
        let parent = parent.unwrap_or(ROOT_PARENT);
        let data = self.request_data(op::GET_OBJECT_HANDLES, &[storage_id, 0, parent])?;
        container::Reader::new(&data).u32_array()
    }

    pub fn object_info(&mut self, handle: u32) -> Result<ObjectInfo> {
        let data = self.request_data(op::GET_OBJECT_INFO, &[handle])?;
        ObjectInfo::parse(&data)
    }

    /// Full 64-bit size. ObjectInfo caps sizes at 4 GiB (0xFFFFFFFF).
    pub fn object_size(&mut self, handle: u32) -> Result<u64> {
        let data = self.request_data(
            op::GET_OBJECT_PROP_VALUE,
            &[handle, prop::OBJECT_SIZE as u32],
        )?;
        container::Reader::new(&data).u64()
    }

    /// List a folder (`None` = storage root) with each entry's info.
    ///
    /// This costs one round trip per entry, which is fine for typical
    /// folders. GetObjectPropList can fetch a whole folder at once later.
    pub fn list(&mut self, storage_id: u32, parent: Option<u32>) -> Result<Vec<Object>> {
        let handles = self.object_handles(storage_id, parent)?;
        let mut out = Vec::with_capacity(handles.len());
        for handle in handles {
            let mut info = self.object_info(handle)?;
            if info.compressed_size == u32::MAX && !info.is_folder() {
                info.size = self.object_size(handle).unwrap_or(info.size);
            }
            out.push(Object { handle, info });
        }
        Ok(out)
    }

    /// Delete a file or folder. Android deletes a folder's contents with
    /// it; devices that refuse (e.g. PartialDeletion) return the error, and
    /// the caller can empty the folder first and try again.
    pub fn delete(&mut self, handle: u32) -> Result<()> {
        // The second parameter is a format filter; 0 means "any".
        let reply = self.transaction(op::DELETE_OBJECT, &[handle, 0])?;
        check(op::DELETE_OBJECT, &reply)
    }

    /// Download an object into `out`.
    ///
    /// `progress` gets the bytes written so far and returns `false` to
    /// cancel, which stops at the next chunk boundary and returns
    /// [`Error::Cancelled`]. Uses Android's 64-bit partial reads when the
    /// device has them, so cancelling is quick; otherwise one GetObject.
    pub fn download(
        &mut self,
        handle: u32,
        size: u64,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<u64> {
        if self.supports(op::GET_PARTIAL_OBJECT_64) {
            let mut offset = 0u64;
            while offset < size {
                let want = (size - offset).min(PARTIAL_CHUNK as u64) as u32;
                let mut got = 0u64;
                let response = self.transaction_streaming(
                    op::GET_PARTIAL_OBJECT_64,
                    &[handle, offset as u32, (offset >> 32) as u32, want],
                    &mut |chunk| {
                        got += chunk.len() as u64;
                        out.write_all(chunk).map_err(Error::Io)
                    },
                )?;
                if response.code != response::OK && offset == 0 && got == 0 {
                    // Some files (Android's own caches, for one) refuse
                    // partial reads but still send whole. Nothing has been
                    // written yet, so try that instead.
                    return self.whole_object(handle, out, progress);
                }
                check_code(op::GET_PARTIAL_OBJECT_64, response.code)?;
                if got == 0 {
                    return Err(Error::Protocol(format!(
                        "device sent no data at offset {offset} of {size}"
                    )));
                }
                offset += got;
                if !progress(offset) {
                    return Err(Error::Cancelled);
                }
            }
            Ok(offset)
        } else {
            self.whole_object(handle, out, progress)
        }
    }

    /// Download with one GetObject. Cancelling only takes effect once the
    /// device has sent the whole file, so partial reads are preferred.
    fn whole_object(
        &mut self,
        handle: u32,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<u64> {
        let mut written = 0u64;
        let mut cancelled = false;
        let response = self.transaction_streaming(op::GET_OBJECT, &[handle], &mut |chunk| {
            if cancelled {
                return Ok(());
            }
            out.write_all(chunk).map_err(Error::Io)?;
            written += chunk.len() as u64;
            cancelled = !progress(written);
            Ok(())
        })?;
        check_code(op::GET_OBJECT, response.code)?;
        if cancelled {
            return Err(Error::Cancelled);
        }
        Ok(written)
    }

    fn supports(&mut self, op: u16) -> bool {
        if self.operations.is_none() {
            self.operations = self.device_info().ok().map(|i| i.operations_supported);
        }
        self.operations
            .as_ref()
            .is_some_and(|ops| ops.contains(&op))
    }

    /// Run an operation that is expected to return data, and require OK.
    fn request_data(&mut self, op: u16, params: &[u32]) -> Result<Vec<u8>> {
        let reply = self.transaction(op, params)?;
        check(op, &reply)?;
        reply
            .data
            .ok_or_else(|| Error::Protocol(format!("operation 0x{op:04X} returned no data")))
    }

    /// Send a command and collect the optional data phase in memory.
    /// For datasets; use [`Self::transaction_streaming`] for file contents.
    pub fn transaction(&mut self, op: u16, params: &[u32]) -> Result<Reply> {
        let mut data: Option<Vec<u8>> = None;
        let response = self.transaction_streaming(op, params, &mut |chunk| {
            data.get_or_insert_with(Vec::new).extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(Reply { data, response })
    }

    /// Send a command, pass the data phase (if any) to `sink` as it
    /// arrives, and return the response container.
    ///
    /// `sink` is called at least once when there is a data phase, possibly
    /// with an empty slice. If it fails, the rest of the data is drained so
    /// the session stays usable, and its error is returned.
    pub fn transaction_streaming(
        &mut self,
        op: u16,
        params: &[u32],
        sink: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<Container> {
        let tid = self.next_transaction;
        self.next_transaction = self.next_transaction.wrapping_add(1);

        let command = container::encode(container_type::COMMAND, op, tid, params);
        self.ep_out
            .transfer_blocking(Buffer::from(command), TIMEOUT)
            .into_result()
            .map_err(transfer_error)?;

        let mut sink_error = None;
        loop {
            let first = self.read_nonempty()?;
            let header = container::Header::parse(&first)?;
            if header.transaction_id != tid {
                return Err(Error::Protocol(format!(
                    "expected transaction {tid}, device answered {}",
                    header.transaction_id
                )));
            }
            match header.kind {
                container_type::DATA => {
                    self.read_data_phase(first, header.length, &mut |chunk| {
                        if sink_error.is_none() {
                            if let Err(e) = sink(chunk) {
                                sink_error = Some(e);
                            }
                        }
                    })?;
                }
                container_type::RESPONSE => {
                    if let Some(e) = sink_error {
                        return Err(e);
                    }
                    return Container::parse(&first);
                }
                other => {
                    return Err(Error::Protocol(format!(
                        "unexpected container type {other} on bulk-in"
                    )))
                }
            }
        }
    }

    /// Stream a data container's payload, starting from its first transfer.
    ///
    /// A declared length of 0xFFFFFFFF means "over 4 GiB": the container
    /// then ends at the first short (or zero-length) transfer.
    fn read_data_phase(
        &mut self,
        first: Vec<u8>,
        declared: u32,
        sink: &mut dyn FnMut(&[u8]),
    ) -> Result<()> {
        let chunk = self.chunk_len();
        let unbounded = declared == u32::MAX;
        let declared = declared as usize;

        let end = if unbounded {
            first.len()
        } else {
            first.len().min(declared)
        };
        sink(&first[HEADER_LEN..end]);
        let mut received = first.len();
        let mut short = first.len() < chunk;

        loop {
            if !unbounded && received >= declared {
                return Ok(());
            }
            if short {
                if unbounded {
                    return Ok(());
                }
                return Err(Error::Protocol(format!(
                    "data ended after {received} of {declared} bytes"
                )));
            }
            let got = self.read_transfer()?;
            short = got.len() < chunk;
            let take = if unbounded {
                got.len()
            } else {
                got.len().min(declared - received)
            };
            sink(&got[..take]);
            received += got.len();
        }
    }

    /// One IN transfer, skipping zero-length packets left over from the
    /// end of a previous container.
    fn read_nonempty(&mut self) -> Result<Vec<u8>> {
        loop {
            let got = self.read_transfer()?;
            if !got.is_empty() {
                return Ok(got);
            }
        }
    }

    fn read_transfer(&mut self) -> Result<Vec<u8>> {
        let chunk = self.chunk_len();
        Ok(self
            .ep_in
            .transfer_blocking(Buffer::new(chunk), TIMEOUT)
            .into_result()
            .map_err(transfer_error)?
            .into_vec())
    }

    /// IN transfer size: a multiple of the packet size, so a full transfer
    /// never ends a container by accident.
    fn chunk_len(&self) -> usize {
        let mps = self.ep_in.max_packet_size().max(1);
        (READ_CHUNK / mps).max(1) * mps
    }
}

impl Drop for MtpDevice {
    fn drop(&mut self) {
        let _ = self.close_session();
    }
}

fn check(op: u16, reply: &Reply) -> Result<()> {
    check_code(op, reply.response.code)
}

fn check_code(op: u16, code: u16) -> Result<()> {
    match code {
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
