//! What can go wrong while exchanging the data.

use reqwest::StatusCode;

#[derive(Debug)]
pub enum Error {
    /// The server could not be reached, or the exchange was cut.
    Network(reqwest::Error),
    /// The server refused the credentials.
    Denied(StatusCode),
    /// Any other answer than the expected one.
    Http(StatusCode),
    /// Content that cannot be read as what it should be.
    Data(serde_json::Error),
    Io(std::io::Error),
    Other(String),
    /// Where one of the above happened.
    At(String, Box<Error>),
}

impl Error {
    pub fn status(status: StatusCode) -> Self {
        match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Self::Denied(status),
            _ => Self::Http(status),
        }
    }

    pub fn at(self, place: impl Into<String>) -> Self {
        Self::At(place.into(), Box::new(self))
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(e) => e.fmt(f),
            Self::Denied(status) | Self::Http(status) => write!(f, "HTTP {status}"),
            Self::Data(e) => e.fmt(f),
            Self::Io(e) => e.fmt(f),
            Self::Other(message) => f.write_str(message),
            Self::At(place, e) => write!(f, "{place} — {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Self::Network(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::Data(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Self::Other(message.to_string())
    }
}

/// The window only shows the message.
impl From<Error> for String {
    fn from(e: Error) -> Self {
        e.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_told_apart_and_says_where() {
        let refused = Error::status(StatusCode::UNAUTHORIZED);
        assert!(matches!(refused, Error::Denied(_)));
        assert_eq!(refused.at("x").to_string(), "x — HTTP 401 Unauthorized");
        assert!(matches!(
            Error::status(StatusCode::NOT_FOUND),
            Error::Http(_)
        ));
    }
}
