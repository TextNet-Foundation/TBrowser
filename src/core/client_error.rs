use std::fmt;
use std::path::PathBuf;

use crate::network::base::{ProtocolVersion, Transport};

use super::tnet_status::status_name;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCategory {
    Net,
    #[allow(dead_code)]
    Trn,
    Ssh,
    Utnp,
    Url,
    Proto,
    #[allow(dead_code)]
    Sec,
    Terr,
}

impl ErrorCategory {
    pub fn prefix(self) -> &'static str {
        match self {
            ErrorCategory::Net => "NET",
            ErrorCategory::Trn => "TRN",
            ErrorCategory::Ssh => "SSH",
            ErrorCategory::Utnp => "UTNP",
            ErrorCategory::Url => "URL",
            ErrorCategory::Proto => "PROTO",
            ErrorCategory::Sec => "SEC",
            ErrorCategory::Terr => "TERR",
        }
    }
}

/// Identifier of a client error page: category + number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ErrorId {
    pub category: ErrorCategory,
    pub number: u16,
}

impl ErrorId {
    pub const fn new(category: ErrorCategory, number: u16) -> Self {
        Self { category, number }
    }

    pub fn code(self) -> String {
        format!("{}-{:03}", self.category.prefix(), self.number)
    }

    /// Settings key suffix, e.g. `net_001` or `terr_031`.
    pub fn key(self) -> String {
        format!(
            "{}_{:03}",
            self.category.prefix().to_ascii_lowercase(),
            self.number
        )
    }

    pub fn title(self) -> &'static str {
        crate::core::settings::client_errors::error_title(self.category, self.number)
            .unwrap_or_else(|| match self.category {
                ErrorCategory::Terr => status_name(self.number),
                _ => "Client error",
            })
    }
}

impl fmt::Display for ErrorId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.code())
    }
}

/// Host key seen during a failed SSH connection, kept so the user can be
/// asked whether to trust it.
#[derive(Debug, Clone)]
pub struct SshHostKey {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    pub fingerprint: String,
    pub openssh: String,
    pub changed_line: Option<usize>,
    pub key_store: Option<PathBuf>,
}

/// A classified error that has a dedicated page in the client error registry.
#[derive(Debug, Clone)]
pub struct ClientError {
    pub id: ErrorId,
    pub message: String,
    pub url: String,
    pub transport: Option<Transport>,
    pub version: Option<ProtocolVersion>,
    pub ssh_key: Option<SshHostKey>,
}

impl ClientError {
    pub fn new(id: ErrorId, message: impl Into<String>) -> Self {
        Self {
            id,
            message: message.into(),
            url: String::new(),
            transport: None,
            version: None,
            ssh_key: None,
        }
    }

    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }

    pub fn with_transport(mut self, transport: Transport) -> Self {
        self.transport = Some(transport);
        self
    }

    pub fn with_version(mut self, version: ProtocolVersion) -> Self {
        self.version = Some(version);
        self
    }

    pub fn with_ssh_key(mut self, key: SshHostKey) -> Self {
        self.ssh_key = Some(key);
        self
    }
}

impl fmt::Display for ClientError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.id.code(), self.message)
    }
}

impl std::error::Error for ClientError {}

/// Wraps a classified error into an `anyhow::Error`.
pub fn cerr(id: ErrorId, message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(ClientError::new(id, message))
}

/// Wraps an SSH host-key error that carries the seen key.
pub fn cerr_key(id: ErrorId, message: impl Into<String>, key: SshHostKey) -> anyhow::Error {
    anyhow::Error::new(ClientError::new(id, message).with_ssh_key(key))
}

/// Wraps a classified error with transport/version context.
pub fn cerr_ctx(
    id: ErrorId,
    transport: Option<Transport>,
    version: Option<ProtocolVersion>,
    message: impl Into<String>,
) -> anyhow::Error {
    let mut error = ClientError::new(id, message);
    error.transport = transport;
    error.version = version;
    anyhow::Error::new(error)
}

/// Returns true when the error chain already contains a classified error.
pub fn is_classified(error: &anyhow::Error) -> bool {
    error
        .chain()
        .any(|cause| cause.downcast_ref::<ClientError>().is_some())
}

/// Adds transport/version context to a classified error (or leaves it
/// untouched when it is not classified).
pub fn attach_context(
    error: anyhow::Error,
    transport: Transport,
    version: Option<ProtocolVersion>,
) -> anyhow::Error {
    if !is_classified(&error) {
        return error;
    }

    let mut client = from_anyhow(&error, "").with_transport(transport);

    if let Some(version) = version {
        client = client.with_version(version);
    }

    if client.message.is_empty() {
        client.message = format!("{error:#}");
    }

    anyhow::Error::new(client)
}

/// Classifies an error unless it already carries a `ClientError`.
pub fn classify(
    error: anyhow::Error,
    id: ErrorId,
    message: impl FnOnce(&anyhow::Error) -> String,
) -> anyhow::Error {
    if is_classified(&error) {
        error
    } else {
        let text = message(&error);
        cerr(id, text)
    }
}

pub fn net(number: u16) -> ErrorId {
    ErrorId::new(ErrorCategory::Net, number)
}

#[allow(dead_code)]
pub fn trn(number: u16) -> ErrorId {
    ErrorId::new(ErrorCategory::Trn, number)
}

pub fn ssh(number: u16) -> ErrorId {
    ErrorId::new(ErrorCategory::Ssh, number)
}

pub fn utnp(number: u16) -> ErrorId {
    ErrorId::new(ErrorCategory::Utnp, number)
}

pub fn url(number: u16) -> ErrorId {
    ErrorId::new(ErrorCategory::Url, number)
}

pub fn proto(number: u16) -> ErrorId {
    ErrorId::new(ErrorCategory::Proto, number)
}

#[allow(dead_code)]
pub fn sec(number: u16) -> ErrorId {
    ErrorId::new(ErrorCategory::Sec, number)
}

pub fn terr(code: u16) -> ErrorId {
    ErrorId::new(ErrorCategory::Terr, code)
}

/// Classifies an `anyhow` error, taking the first `ClientError` from its chain.
pub fn from_anyhow(error: &anyhow::Error, url: &str) -> ClientError {
    for cause in error.chain() {
        if let Some(client) = cause.downcast_ref::<ClientError>() {
            let mut client = client.clone();
            if client.url.is_empty() {
                client = client.with_url(url);
            }
            if client.message.is_empty() {
                client.message = format!("{error:#}");
            }
            return client;
        }
    }

    ClientError {
        id: net(1),
        message: format!("{error:#}"),
        url: url.to_string(),
        transport: None,
        version: None,
        ssh_key: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_keys_are_padded() {
        assert_eq!(net(1).code(), "NET-001");
        assert_eq!(net(1).key(), "net_001");
        assert_eq!(terr(31).code(), "TERR-031");
        assert_eq!(terr(31).key(), "terr_031");
    }

    #[test]
    fn from_anyhow_finds_the_classified_error_in_the_chain() {
        let error = cerr(ssh(2), "key changed").context("outer");

        let client = from_anyhow(&error, "tmutps://example.tnet/");

        assert_eq!(client.id, ssh(2));
        assert_eq!(client.message, "key changed");
        assert_eq!(client.url, "tmutps://example.tnet/");
    }

    #[test]
    fn from_anyhow_wraps_unclassified_errors_as_net_001() {
        let error = anyhow::anyhow!("plain failure");

        let client = from_anyhow(&error, "tmutp://example.tnet/");

        assert_eq!(client.id, net(1));
        assert!(client.message.contains("plain failure"));
    }

    #[test]
    fn classify_keeps_an_existing_classification() {
        let error = classify(cerr(proto(7), "too many"), net(1), |_| "wrapped".into());

        assert_eq!(from_anyhow(&error, "").id, proto(7));
    }

    #[test]
    fn attach_context_adds_transport_and_version() {
        let error = attach_context(
            cerr(ssh(1), "untrusted"),
            Transport::Ssh,
            Some(ProtocolVersion::V2),
        );
        let client = from_anyhow(&error, "");

        assert_eq!(client.transport, Some(Transport::Ssh));
        assert_eq!(client.version, Some(ProtocolVersion::V2));
    }
}
