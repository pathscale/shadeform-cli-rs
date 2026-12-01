use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// Non-2xx reply. Body is the API's error text, never request data.
    Http {
        status: u16,
        body: String,
    },
    Auth(String),
    NotFound(String),
    Net(String),
    Json(String),
    Usage(String),
    Io(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn exit_code(&self) -> i32 {
        match self {
            Error::Http {
                status: 401 | 403, ..
            }
            | Error::Auth(_) => 3,
            Error::Http { status: 404, .. } | Error::NotFound(_) => 4,
            Error::Http { .. } | Error::Json(_) | Error::Io(_) => 1,
            Error::Usage(_) => 2,
            Error::Net(_) => 5,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Error::Http { .. } => "http",
            Error::Auth(_) => "auth",
            Error::NotFound(_) => "not_found",
            Error::Net(_) => "network",
            Error::Json(_) => "json",
            Error::Usage(_) => "usage",
            Error::Io(_) => "io",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http { status, body } => write!(f, "HTTP {status}: {body}"),
            Error::Auth(m) => write!(f, "auth: {m}"),
            Error::NotFound(m) => write!(f, "not found: {m}"),
            Error::Net(m) => write!(f, "network: {m}"),
            Error::Json(m) => write!(f, "json: {m}"),
            Error::Usage(m) => write!(f, "usage: {m}"),
            Error::Io(m) => write!(f, "io: {m}"),
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}
