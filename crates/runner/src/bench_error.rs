use std::{fmt, io};

#[derive(Debug)]
pub(crate) struct Error {
    pub status: &'static str,
    pub detail: String,
    pub code: u8,
}

impl Error {
    pub fn new(status: &'static str, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
            code: 1,
        }
    }

    pub fn invalid(detail: impl Into<String>) -> Self {
        Self {
            code: 2,
            ..Self::new("invalid_suite", detail)
        }
    }

    pub fn full(detail: impl Into<String>) -> Self {
        Self::new("disk_full", detail)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}: {}", self.status, self.detail)
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        if matches!(error.raw_os_error(), Some(libc::ENOSPC | libc::EDQUOT)) {
            return Self::full(error.to_string());
        }
        Self::new("io_failure", error.to_string())
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        if error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull) {
            return Self::full(error.to_string());
        }
        Self::new("store_error", error.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::new("record_error", error.to_string())
    }
}

pub(crate) type Result<T> = std::result::Result<T, Error>;
