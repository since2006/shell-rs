//! Where files live: anything that can list, read, write and delete them.
//!
//! Paths are relative to the root the user chose and use `/`. Arguments are
//! owned, so a store can be written in Swift or Kotlin later and handed in
//! through the bindings (iCloud Drive wants the system's file coordination,
//! for one).

mod local;
mod memory;
mod s3;
mod webdav;

pub use local::LocalFolderStore;
pub(crate) use local::tag_base;
pub use memory::{MemoryStore, Op};
pub use s3::{S3Location, S3Store};
pub use webdav::WebDavStore;

use crate::{CertificateProblem, StoreError};

/// A request that got no answer: it timed out, TLS refused the server's
/// certificate, or it could not be sent, with every reason why. reqwest's
/// own text names only the address.
pub(crate) fn unanswered(error: reqwest::Error) -> StoreError {
    if error.is_timeout() {
        return StoreError::Timeout;
    }
    if let Some(problem) = certificate_problem(&error) {
        return StoreError::Certificate(problem);
    }
    StoreError::Unavailable(with_causes(&error))
}

/// The certificate TLS refused somewhere in `error`'s causes. An
/// `io::Error` hides the error it carries from `source`, so that one is
/// followed down too, with all of its own causes.
fn certificate_problem(error: &(dyn std::error::Error + 'static)) -> Option<CertificateProblem> {
    if let Some(rustls::Error::InvalidCertificate(why)) = error.downcast_ref::<rustls::Error>() {
        return Some(certificate_refused(why));
    }
    if let Some(carried) = error
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::get_ref)
        && let Some(problem) = certificate_problem(carried)
    {
        return Some(problem);
    }
    certificate_problem(error.source()?)
}

fn certificate_refused(why: &rustls::CertificateError) -> CertificateProblem {
    use rustls::CertificateError as Why;

    match why {
        Why::UnknownIssuer | Why::BadSignature => CertificateProblem::Untrusted,
        Why::NotValidForName | Why::NotValidForNameContext { .. } => CertificateProblem::WrongName,
        Why::Expired
        | Why::ExpiredContext { .. }
        | Why::NotValidYet
        | Why::NotValidYetContext { .. } => CertificateProblem::Expired,
        // The system's own words, not rustls's wrapping of them.
        Why::Other(said) => CertificateProblem::Other(said.to_string()),
        other => CertificateProblem::Other(other.to_string()),
    }
}

/// `error` and each of its causes that says something new, joined by `: `.
fn with_causes(error: &(dyn std::error::Error + 'static)) -> String {
    let mut text = error.to_string();
    let mut next = error.source();
    while let Some(cause) = next {
        let said = cause.to_string();
        if !said.is_empty() && !text.contains(&said) {
            text.push_str(": ");
            text.push_str(&said);
        }
        next = cause.source();
    }
    text
}

/// A file in a listing. `etag` changes whenever the file does; equal tags
/// mean the file need not be read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteFile {
    pub name: String,
    pub etag: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched {
    pub bytes: Vec<u8>,
    pub etag: String,
}

impl Fetched {
    /// The tag to know the file by, `listed` just before it was read: the
    /// listing's. The next listing is compared with it, and a server checks
    /// a write's condition against it, while a WebDAV gateway that hands
    /// reads on to the storage behind it gives another ETag there, or none.
    /// Only when the size is the listing's as well, though: a cache on the
    /// way may still give the file as it was, which under the new tag would
    /// not be read again, or would be written over the new one.
    pub(crate) fn tag(&self, listed: &RemoteFile) -> String {
        if self.bytes.len() as u64 == listed.size {
            listed.etag.clone()
        } else {
            self.etag.clone()
        }
    }
}

/// When a write may happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PutCondition {
    Overwrite,
    /// Only if there is no such file yet.
    Absent,
    /// Only if the file is still the one with this tag.
    Matches(String),
}

pub trait SyncStore: Send + Sync {
    /// The files directly in `dir`, not in its subfolders. A folder that
    /// does not exist lists as empty.
    fn list(&self, dir: String) -> Result<Vec<RemoteFile>, StoreError>;
    /// The file, or `TooLarge` without reading it all when it is larger
    /// than `max_bytes`.
    fn get(&self, path: String, max_bytes: u64) -> Result<Fetched, StoreError>;
    /// Write the file, making the folders it needs; returns its new tag.
    fn put(&self, path: String, bytes: Vec<u8>, cond: PutCondition) -> Result<String, StoreError>;
    fn delete(&self, path: String) -> Result<(), StoreError>;
}

#[cfg(test)]
mod tests {
    use std::fmt;

    use rustls::CertificateError as Why;

    use super::*;

    /// An error carrying TLS's in an `io::Error`, as the connection hands it on.
    #[derive(Debug)]
    struct Sending(std::io::Error);

    impl fmt::Display for Sending {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("error sending request")
        }
    }

    impl std::error::Error for Sending {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }

    fn refusing(why: Why) -> Sending {
        Sending(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            rustls::Error::InvalidCertificate(why),
        ))
    }

    #[test]
    fn what_tls_refused_in_a_certificate_is_found_under_the_io_error() {
        for (why, problem) in [
            (Why::UnknownIssuer, CertificateProblem::Untrusted),
            (Why::NotValidForName, CertificateProblem::WrongName),
            (Why::Expired, CertificateProblem::Expired),
            (Why::NotValidYet, CertificateProblem::Expired),
            (
                Why::Revoked,
                CertificateProblem::Other(Why::Revoked.to_string()),
            ),
        ] {
            assert_eq!(certificate_problem(&refusing(why)), Some(problem));
        }
        // Carried a level deeper: an io::Error around another error whose
        // cause carries TLS's, as on Linux.
        let deeper = Sending(std::io::Error::other(refusing(Why::UnknownIssuer)));
        assert_eq!(
            certificate_problem(&deeper),
            Some(CertificateProblem::Untrusted)
        );
        let down = Sending(std::io::Error::from(std::io::ErrorKind::ConnectionRefused));
        assert_eq!(certificate_problem(&down), None);
        assert_eq!(
            with_causes(&down),
            "error sending request: connection refused"
        );
    }
}
