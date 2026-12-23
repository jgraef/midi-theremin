mod input;
mod output;

pub use input::MidiInput;
pub use output::MidiOutput;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Port not found")]
    PortNotFound,

    #[error(transparent)]
    Init(#[from] midir::InitError),

    #[error(transparent)]
    PortInfo(#[from] midir::PortInfoError),

    #[error(transparent)]
    SendError(#[from] midir::SendError),

    #[error("Invalid port")]
    InvalidPort,

    #[error("{0}")]
    Other(&'static str),

    #[error("{0}")]
    Encode(&'static str),

    #[error(transparent)]
    Decode(midly::Error),
}

impl From<midir::ConnectErrorKind> for Error {
    #[inline]
    fn from(value: midir::ConnectErrorKind) -> Self {
        match value {
            midir::ConnectErrorKind::InvalidPort => Self::InvalidPort,
            midir::ConnectErrorKind::Other(message) => Self::Other(message),
        }
    }
}

impl<T> From<midir::ConnectError<T>> for Error {
    #[inline]
    fn from(value: midir::ConnectError<T>) -> Self {
        value.kind().into()
    }
}

pub trait PortSelector {
    fn select(&mut self, id: &str, name: &str) -> bool;
}

pub struct NameContains<'a> {
    pattern: &'a str,
}

impl<'a> NameContains<'a> {
    #[inline]
    pub fn new(pattern: &'a str) -> Self {
        Self { pattern }
    }
}

impl<'a> PortSelector for NameContains<'a> {
    #[inline]
    fn select(&mut self, id: &str, name: &str) -> bool {
        let _ = id;
        name.contains(self.pattern)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options<'a> {
    pub client_name: &'a str,
    pub port_name: &'a str,
}
