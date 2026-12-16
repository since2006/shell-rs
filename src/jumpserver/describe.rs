//! The wizard's words: why a read from the bastion failed, in the
//! interface language.

use gpui_kit::SharedString;

use crate::i18n::t;

/// Why reading the bastion failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchError {
    /// The address is not an HTTP(S) URL with a host in it.
    BadAddress,
    /// The bastion refused the credentials.
    Auth { message: String },
    /// The account wants a one-time code: a password cannot answer, an
    /// AccessKey is the way.
    Mfa,
    /// The account may call the API but not this part of it.
    Permission { message: String },
    /// The bastion could not be reached, or answered strangely.
    Unreachable { message: String },
}

impl FetchError {
    /// What the dialog says under the form.
    pub fn message(&self) -> SharedString {
        let (key, message) = match self {
            FetchError::BadAddress => return t!("jumpserver.fetch.bad_address"),
            FetchError::Mfa => return t!("jumpserver.fetch.mfa"),
            FetchError::Auth { message } => ("jumpserver.fetch.auth_failed", message),
            FetchError::Permission { message } => ("jumpserver.fetch.permission", message),
            FetchError::Unreachable { message } => ("jumpserver.fetch.unreachable", message),
        };
        match message.as_str() {
            "" => t!(key),
            message => t!("jumpserver.fetch.reason", what = t!(key), reason = message),
        }
    }
}

/// The API client's error as the wizard's own.
pub fn api_error(error: shellrs_jumpserver::Error) -> FetchError {
    use shellrs_jumpserver::Error as Api;
    match error {
        Api::BadUrl(_) => FetchError::BadAddress,
        Api::AuthFailed { message } => FetchError::Auth { message },
        Api::MfaRequired => FetchError::Mfa,
        Api::PermissionDenied { message } | Api::AccountInvalid { message } => {
            FetchError::Permission { message }
        }
        Api::Network(message) | Api::BadResponse { message } => FetchError::Unreachable { message },
        Api::NotFound => FetchError::Permission {
            message: String::new(),
        },
        Api::RateLimited => FetchError::Unreachable {
            message: String::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fetch_error_says_what_happened_in_either_language() {
        crate::i18n::isolate_thread();
        assert_eq!(
            FetchError::BadAddress.message(),
            "请输入堡垒机的地址：https://jms.example.com 这样的形式"
        );
        assert_eq!(
            FetchError::Auth {
                message: "用户名或密码不正确".into()
            }
            .message(),
            "堡垒机拒绝了登录：用户名或密码不正确"
        );
        assert_eq!(
            FetchError::Permission {
                message: String::new()
            }
            .message(),
            "堡垒机拒绝了这次读取"
        );
        crate::i18n::set_locale("en");
        assert_eq!(
            FetchError::Auth {
                message: "wrong password".into()
            }
            .message(),
            "The bastion host refused the credentials: wrong password"
        );
    }
}
