use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum UbError {
    InvalidArg(String),
    NotFound(String),
    Busy,
    Cancelled,
    Io(String),
    Internal(String),
    Unsupported(String),
    Model(String),
}

impl UbError {
    pub fn code(&self) -> i32 {
        match self {
            UbError::InvalidArg(_) => 1,
            UbError::NotFound(_) => 2,
            UbError::Busy => 3,
            UbError::Cancelled => 4,
            UbError::Io(_) => 5,
            UbError::Internal(_) => 6,
            UbError::Unsupported(_) => 7,
            UbError::Model(_) => 8,
        }
    }
}

impl fmt::Display for UbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UbError::InvalidArg(m) => write!(f, "invalid argument: {m}"),
            UbError::NotFound(m) => write!(f, "not found: {m}"),
            UbError::Busy => write!(f, "a benchmark run is already in progress"),
            UbError::Cancelled => write!(f, "run cancelled"),
            UbError::Io(m) => write!(f, "io error: {m}"),
            UbError::Internal(m) => write!(f, "internal error: {m}"),
            UbError::Unsupported(m) => write!(f, "unsupported: {m}"),
            UbError::Model(m) => write!(f, "model error: {m}"),
        }
    }
}

impl std::error::Error for UbError {}

impl From<std::io::Error> for UbError {
    fn from(e: std::io::Error) -> Self {
        UbError::Io(e.to_string())
    }
}
impl From<serde_json::Error> for UbError {
    fn from(e: serde_json::Error) -> Self {
        UbError::InvalidArg(format!("json: {e}"))
    }
}
impl From<rusqlite::Error> for UbError {
    fn from(e: rusqlite::Error) -> Self {
        UbError::Io(format!("sqlite: {e}"))
    }
}

pub type Result<T> = std::result::Result<T, UbError>;