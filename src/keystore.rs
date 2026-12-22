//! Per-person Google credentials for the `buzz-meet` CLI, in the OS keychain.
//!
//! - macOS: login Keychain.
//! - Linux: Secret Service (for example gnome-keyring or KWallet).
//! - Windows: Credential Manager.
//!
//! Entry: service `buzz-meet`, account `google`. Like Buzz's own CLI, the
//! credentials are never written to a file, and they never leave the machine.
//! Nothing here is used by `meet-bot`.

use serde::{Deserialize, Serialize};

/// Keychain service name.
pub const SERVICE: &str = "buzz-meet";
/// Keychain account name.
pub const ACCOUNT: &str = "google";

/// Errors reading or writing the OS keychain.
#[derive(Debug, thiserror::Error)]
pub enum KeystoreError {
    /// No keychain could be reached, or it refused the operation.
    #[error(
        "the OS keychain refused access or could not be reached ({0}). On macOS this \
         happens after buzz-meet is updated: run `buzz-meet status` in Terminal once \
         and choose Always Allow. On Linux, start a Secret Service such as \
         gnome-keyring. buzz-meet never writes Google credentials to files."
    )]
    Unavailable(String),
    /// The stored entry is not a credentials record this version understands.
    #[error("the stored buzz-meet credentials are unreadable ({0}); run `buzz-meet logout`, then `buzz-meet auth`")]
    Corrupt(String),
}

/// Everything `buzz-meet create` needs, stored as one JSON record.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredCredentials {
    /// OAuth client ID (Desktop app client).
    pub client_id: String,
    /// OAuth client secret. Google does not treat desktop secrets as
    /// confidential, but it is kept with the token anyway.
    pub client_secret: String,
    /// Long-lived refresh token, scoped to creating Meet spaces.
    pub refresh_token: String,
    /// The connected account, for display only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

impl StoredCredentials {
    /// The subset `MeetClient` needs.
    pub fn google(&self) -> crate::google::GoogleCredentials {
        crate::google::GoogleCredentials {
            client_id: self.client_id.clone(),
            client_secret: self.client_secret.clone(),
            refresh_token: self.refresh_token.clone(),
        }
    }
}

/// Human-readable name of the store, for messages.
pub fn location() -> String {
    let store = if cfg!(target_os = "macos") {
        "macOS Keychain"
    } else if cfg!(windows) {
        "Windows Credential Manager"
    } else {
        "Secret Service keyring"
    };
    format!("{store} ({SERVICE}/{ACCOUNT})")
}

/// Save (or replace) the credentials.
pub fn save(creds: &StoredCredentials) -> Result<(), KeystoreError> {
    let json = serde_json::to_string(creds).map_err(|e| KeystoreError::Corrupt(e.to_string()))?;
    imp::write(Some(&json))
}

/// Load the credentials; `Ok(None)` when no account is connected.
pub fn load() -> Result<Option<StoredCredentials>, KeystoreError> {
    match imp::read()? {
        None => Ok(None),
        Some(json) => serde_json::from_str(&json)
            .map(Some)
            .map_err(|e| KeystoreError::Corrupt(e.to_string())),
    }
}

/// Delete the credentials. Deleting a missing entry is not an error.
pub fn delete() -> Result<(), KeystoreError> {
    imp::write(None)
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod imp {
    use super::{KeystoreError, ACCOUNT, SERVICE};

    fn unavailable(e: keyring::Error) -> KeystoreError {
        KeystoreError::Unavailable(e.to_string())
    }

    fn entry() -> Result<keyring::Entry, KeystoreError> {
        keyring::Entry::new(SERVICE, ACCOUNT).map_err(unavailable)
    }

    pub fn read() -> Result<Option<String>, KeystoreError> {
        match entry()?.get_password() {
            Ok(json) => Ok(Some(json)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(unavailable(e)),
        }
    }

    pub fn write(json: Option<&str>) -> Result<(), KeystoreError> {
        let entry = entry()?;
        match json {
            Some(json) => entry.set_password(json).map_err(unavailable),
            None => match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(unavailable(e)),
            },
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod imp {
    use super::KeystoreError;

    fn unsupported() -> KeystoreError {
        KeystoreError::Unavailable("this platform is not supported yet".into())
    }

    pub fn read() -> Result<Option<String>, KeystoreError> {
        Err(unsupported())
    }

    pub fn write(_json: Option<&str>) -> Result<(), KeystoreError> {
        Err(unsupported())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_round_trips_and_omits_missing_email() {
        let creds = StoredCredentials {
            client_id: "id".into(),
            client_secret: "secret".into(),
            refresh_token: "1//rt".into(),
            email: None,
        };
        let json = serde_json::to_string(&creds).unwrap();
        assert!(!json.contains("email"));
        assert_eq!(
            serde_json::from_str::<StoredCredentials>(&json).unwrap(),
            creds
        );
    }

    /// The real Credential Manager, under a name of its own. CI has no Keychain
    /// or Secret Service to do the same with. Windows keeps at most 2560 bytes
    /// per entry in UTF-16, so the token here is the longest Google documents.
    #[cfg(windows)]
    #[test]
    fn credential_manager_keeps_a_record_of_the_longest_size() {
        let creds = StoredCredentials {
            client_id: "1".repeat(80),
            client_secret: "s".repeat(40),
            refresh_token: "r".repeat(512),
            email: Some("e".repeat(100)),
        };
        let json = serde_json::to_string(&creds).unwrap();
        let entry = keyring::Entry::new("buzz-meet-test", ACCOUNT).unwrap();
        entry.set_password(&json).unwrap();
        assert_eq!(entry.get_password().unwrap(), json);
        entry.delete_credential().unwrap();
        assert!(matches!(entry.get_password(), Err(keyring::Error::NoEntry)));
    }
}
