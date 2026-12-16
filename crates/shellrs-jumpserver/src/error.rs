//! Why a JumpServer request failed, typed so the app can say what to do.

use thiserror::Error;

#[derive(Clone, Debug, Error)]
pub enum Error {
    /// The server could not be reached, or said nothing sensible.
    #[error("network: {0}")]
    Network(String),
    /// The address is not an HTTP(S) URL.
    #[error("bad url: {0}")]
    BadUrl(String),
    /// The login was refused, or a key no longer works. `message` is what
    /// the server said, when it said anything.
    #[error("auth failed: {message}")]
    AuthFailed { message: String },
    /// The account the password belongs to wants a one-time code: a saved
    /// password cannot answer it, so password auth cannot work here.
    #[error("mfa required")]
    MfaRequired,
    /// The account may call the API but not this part of it.
    #[error("permission denied: {message}")]
    PermissionDenied { message: String },
    /// The asset, node or account is gone.
    #[error("not found")]
    NotFound,
    /// The bastion did not accept the account a connection token named:
    /// the account is not one this user may use on that asset (or the
    /// server calls it by another alias).
    #[error("account not found: {message}")]
    AccountInvalid { message: String },
    /// Too many requests; try later.
    #[error("rate limited")]
    RateLimited,
    /// The server answered, but not with what this client knows.
    #[error("bad response: {message}")]
    BadResponse { message: String },
}

impl Error {
    /// The server's own words, when it gave any.
    pub fn message(&self) -> String {
        match self {
            Error::Network(text) | Error::BadUrl(text) | Error::BadResponse { message: text } => {
                text.clone()
            }
            Error::AuthFailed { message } | Error::PermissionDenied { message } => message.clone(),
            Error::AccountInvalid { message } => message.clone(),
            Error::MfaRequired => "mfa required".to_string(),
            Error::NotFound => "not found".to_string(),
            Error::RateLimited => "rate limited".to_string(),
        }
    }
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        Error::Network(error.to_string())
    }
}
