use std::{fmt, io};

pub type Result<T> = std::result::Result<T, Error>;

/// Loading and lookup failures. Corrupt data is reported, never indexed unchecked.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Json(serde_json::Error),
    FileSize,
    MetaData,
    Database,
    IpFormat,
    UnsupportedLanguage,
    UnsupportedIpv4,
    UnsupportedIpv6,
    DataNotExists,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "IP database I/O error: {e}"),
            Self::Json(e) => write!(f, "IP database JSON error: {e}"),
            Self::FileSize => f.write_str("IP database file size error"),
            Self::MetaData => f.write_str("IP database metadata error"),
            Self::Database => f.write_str("IP database data error"),
            Self::IpFormat => f.write_str("query IP format error"),
            Self::UnsupportedLanguage => f.write_str("language not supported"),
            Self::UnsupportedIpv4 => f.write_str("IPv4 not supported"),
            Self::UnsupportedIpv6 => f.write_str("IPv6 not supported"),
            Self::DataNotExists => f.write_str("data does not exist"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}
