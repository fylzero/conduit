//! Numeric codes from the PTP (ISO 15740) and MTP 1.1 specifications.

/// Container types: the second field of every container header.
pub mod container_type {
    pub const COMMAND: u16 = 0x0001;
    pub const DATA: u16 = 0x0002;
    pub const RESPONSE: u16 = 0x0003;
    pub const EVENT: u16 = 0x0004;
}

/// Operation codes sent in command containers.
pub mod op {
    pub const GET_DEVICE_INFO: u16 = 0x1001;
    pub const OPEN_SESSION: u16 = 0x1002;
    pub const CLOSE_SESSION: u16 = 0x1003;
    pub const GET_STORAGE_IDS: u16 = 0x1004;
    pub const GET_STORAGE_INFO: u16 = 0x1005;
    pub const GET_NUM_OBJECTS: u16 = 0x1006;
    pub const GET_OBJECT_HANDLES: u16 = 0x1007;
    pub const GET_OBJECT_INFO: u16 = 0x1008;
    pub const GET_OBJECT: u16 = 0x1009;
    pub const DELETE_OBJECT: u16 = 0x100B;
    pub const SEND_OBJECT_INFO: u16 = 0x100C;
    pub const SEND_OBJECT: u16 = 0x100D;
    pub const GET_PARTIAL_OBJECT: u16 = 0x101B;
    pub const GET_OBJECT_PROP_VALUE: u16 = 0x9803;
    /// Android extension: 64-bit offset partial read.
    pub const GET_PARTIAL_OBJECT_64: u16 = 0x95C1;
}

/// MTP object property codes.
pub mod prop {
    pub const OBJECT_SIZE: u16 = 0xDC04;
}

/// Object format codes.
pub mod format {
    /// A folder.
    pub const ASSOCIATION: u16 = 0x3001;
}

/// What an operation does, in words, for error messages.
pub fn op_description(code: u16) -> &'static str {
    match code {
        op::GET_DEVICE_INFO => "reading the phone's details",
        op::OPEN_SESSION => "opening the phone",
        op::CLOSE_SESSION => "closing the phone",
        op::GET_STORAGE_IDS | op::GET_STORAGE_INFO => "reading the phone's storage",
        op::GET_NUM_OBJECTS | op::GET_OBJECT_HANDLES => "listing a folder",
        op::GET_OBJECT_INFO | op::GET_OBJECT_PROP_VALUE => "reading a file's details",
        op::GET_OBJECT | op::GET_PARTIAL_OBJECT | op::GET_PARTIAL_OBJECT_64 => "reading the file",
        op::DELETE_OBJECT => "deleting",
        op::SEND_OBJECT_INFO | op::SEND_OBJECT => "sending a file",
        _ => "talking to the phone",
    }
}

/// Response codes returned in response containers.
pub mod response {
    pub const OK: u16 = 0x2001;
    pub const GENERAL_ERROR: u16 = 0x2002;
    pub const SESSION_NOT_OPEN: u16 = 0x2003;
    pub const INVALID_TRANSACTION_ID: u16 = 0x2004;
    pub const OPERATION_NOT_SUPPORTED: u16 = 0x2005;
    pub const PARAMETER_NOT_SUPPORTED: u16 = 0x2006;
    pub const INCOMPLETE_TRANSFER: u16 = 0x2007;
    pub const INVALID_STORAGE_ID: u16 = 0x2008;
    pub const INVALID_OBJECT_HANDLE: u16 = 0x2009;
    pub const STORE_FULL: u16 = 0x200C;
    pub const STORE_READ_ONLY: u16 = 0x200E;
    pub const ACCESS_DENIED: u16 = 0x200F;
    pub const PARTIAL_DELETION: u16 = 0x2012;
    pub const OBJECT_WRITE_PROTECTED: u16 = 0x200D;
    pub const DEVICE_BUSY: u16 = 0x2019;
    pub const SESSION_ALREADY_OPEN: u16 = 0x201E;

    /// Human-readable name for a response code, for error messages.
    pub fn name(code: u16) -> &'static str {
        match code {
            OK => "OK",
            GENERAL_ERROR => "GeneralError",
            SESSION_NOT_OPEN => "SessionNotOpen",
            INVALID_TRANSACTION_ID => "InvalidTransactionID",
            OPERATION_NOT_SUPPORTED => "OperationNotSupported",
            PARAMETER_NOT_SUPPORTED => "ParameterNotSupported",
            INCOMPLETE_TRANSFER => "IncompleteTransfer",
            INVALID_STORAGE_ID => "InvalidStorageID",
            INVALID_OBJECT_HANDLE => "InvalidObjectHandle",
            STORE_FULL => "StoreFull",
            STORE_READ_ONLY => "StoreReadOnly",
            ACCESS_DENIED => "AccessDenied",
            PARTIAL_DELETION => "PartialDeletion",
            OBJECT_WRITE_PROTECTED => "ObjectWriteProtected",
            DEVICE_BUSY => "DeviceBusy",
            SESSION_ALREADY_OPEN => "SessionAlreadyOpen",
            _ => "Unknown",
        }
    }
}
