//! Linux Secret Service (`org.freedesktop.secrets`) credential storage backed by `keyring`.
//!
//! Uses pure-Rust D-Bus Secret Service (`sync-secret-service` + `crypto-rust`), supporting
//! both GNOME Keyring (Ubuntu) and KWallet 6 (KDE Plasma) without unsafe FFI or C `libsecret`.

use keyring::{Entry, Error as KeyringError};
use lyrics_types::{CoreError, CoreResult, ErrorCode};

const SERVICE_NAME: &str = "LyricsAnywhere";

/// Internal abstraction allowing deterministic unit tests in headless CI environments
/// where no live D-Bus Secret Service daemon is running.
trait SecretBackend {
    fn get_password(&self, account: &str) -> Result<String, KeyringError>;
    fn set_password(&self, account: &str, value: &str) -> Result<(), KeyringError>;
    fn delete_credential(&self, account: &str) -> Result<(), KeyringError>;
}

struct KeyringSecretBackend;

impl SecretBackend for KeyringSecretBackend {
    fn get_password(&self, account: &str) -> Result<String, KeyringError> {
        let entry = Entry::new(SERVICE_NAME, account)?;
        entry.get_password()
    }

    fn set_password(&self, account: &str, value: &str) -> Result<(), KeyringError> {
        let entry = Entry::new(SERVICE_NAME, account)?;
        entry.set_password(value)
    }

    fn delete_credential(&self, account: &str) -> Result<(), KeyringError> {
        let entry = Entry::new(SERVICE_NAME, account)?;
        entry.delete_credential()
    }
}

/// Retrieves a secret by account key from Linux Secret Service (GNOME Keyring / KWallet).
pub fn get_secret(account: &str) -> CoreResult<Option<String>> {
    get_secret_with(&KeyringSecretBackend, account)
}

/// Stores or overwrites a secret in Linux Secret Service; deletes the entry if `value` is blank.
pub fn set_secret(account: &str, value: &str) -> CoreResult<()> {
    set_secret_with(&KeyringSecretBackend, account, value)
}

/// Deletes a secret entry from Linux Secret Service if present.
pub fn delete_secret(account: &str) -> CoreResult<()> {
    delete_secret_with(&KeyringSecretBackend, account)
}

fn validate_account(account: &str) -> CoreResult<&str> {
    let trimmed = account.trim();
    if trimmed.is_empty() {
        return Err(CoreError::new(
            ErrorCode::InvalidConfig,
            "Secret account key must not be empty",
        ));
    }
    Ok(trimmed)
}

fn get_secret_with<B: SecretBackend>(backend: &B, account: &str) -> CoreResult<Option<String>> {
    let account = validate_account(account)?;
    match backend.get_password(account) {
        Ok(secret) => Ok(Some(secret)),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(err) => Err(map_keyring_error("read", err)),
    }
}

fn set_secret_with<B: SecretBackend>(backend: &B, account: &str, value: &str) -> CoreResult<()> {
    let account = validate_account(account)?;
    if value.trim().is_empty() {
        return delete_secret_with(backend, account);
    }

    backend
        .set_password(account, value)
        .map_err(|err| map_keyring_error("write", err))
}

fn delete_secret_with<B: SecretBackend>(backend: &B, account: &str) -> CoreResult<()> {
    let account = validate_account(account)?;
    match backend.delete_credential(account) {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(err) => Err(map_keyring_error("delete", err)),
    }
}

fn map_keyring_error(action: &str, err: KeyringError) -> CoreError {
    match err {
        KeyringError::NoStorageAccess(detail) => CoreError::new(
            ErrorCode::StorageError,
            format!(
                "Linux Secret Service is locked or unavailable while attempting to {action} credentials. \
                 Ensure GNOME Keyring or KWallet is running and unlocked."
            ),
        )
        .with_detail(detail.to_string()),
        other => CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to {action} secret in Linux Secret Service"),
        )
        .with_detail(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct InMemorySecretBackend {
        entries: Mutex<HashMap<String, String>>,
    }

    impl SecretBackend for InMemorySecretBackend {
        fn get_password(&self, account: &str) -> Result<String, KeyringError> {
            self.entries
                .lock()
                .expect("lock entries")
                .get(account)
                .cloned()
                .ok_or(KeyringError::NoEntry)
        }

        fn set_password(&self, account: &str, value: &str) -> Result<(), KeyringError> {
            self.entries
                .lock()
                .expect("lock entries")
                .insert(account.to_string(), value.to_string());
            Ok(())
        }

        fn delete_credential(&self, account: &str) -> Result<(), KeyringError> {
            let removed = self.entries.lock().expect("lock entries").remove(account);
            if removed.is_some() {
                Ok(())
            } else {
                Err(KeyringError::NoEntry)
            }
        }
    }

    struct LockedKeyringBackend;

    impl SecretBackend for LockedKeyringBackend {
        fn get_password(&self, _account: &str) -> Result<String, KeyringError> {
            Err(KeyringError::NoStorageAccess(Box::new(
                std::io::Error::other("collection locked"),
            )))
        }

        fn set_password(&self, _account: &str, _value: &str) -> Result<(), KeyringError> {
            Err(KeyringError::NoStorageAccess(Box::new(
                std::io::Error::other("org.freedesktop.secrets not running"),
            )))
        }

        fn delete_credential(&self, _account: &str) -> Result<(), KeyringError> {
            Err(KeyringError::PlatformFailure(Box::new(
                std::io::Error::other("D-Bus session unavailable"),
            )))
        }
    }

    #[test]
    fn crud_roundtrip_and_blank_value_deletes_entry() {
        let backend = InMemorySecretBackend::default();

        // Missing key returns Ok(None) and deleting missing key is a no-op.
        assert_eq!(get_secret_with(&backend, "llm:gemini").unwrap(), None);
        delete_secret_with(&backend, "llm:gemini").unwrap();

        // Store and retrieve secret.
        set_secret_with(&backend, "llm:gemini", "sk-secret-1").unwrap();
        assert_eq!(
            get_secret_with(&backend, "llm:gemini").unwrap().as_deref(),
            Some("sk-secret-1")
        );

        // Overwrite existing secret.
        set_secret_with(&backend, "llm:gemini", "sk-secret-2").unwrap();
        assert_eq!(
            get_secret_with(&backend, "llm:gemini").unwrap().as_deref(),
            Some("sk-secret-2")
        );

        // Blank value removes the stored credential instead of persisting empty text.
        set_secret_with(&backend, "llm:gemini", "   ").unwrap();
        assert_eq!(get_secret_with(&backend, "llm:gemini").unwrap(), None);
    }

    #[test]
    fn rejects_empty_account_keys() {
        let backend = InMemorySecretBackend::default();
        let err = set_secret_with(&backend, "   ", "sk-test").unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidConfig);
        assert_eq!(
            get_secret_with(&backend, "").unwrap_err().code,
            ErrorCode::InvalidConfig
        );
        assert_eq!(
            delete_secret_with(&backend, "").unwrap_err().code,
            ErrorCode::InvalidConfig
        );
    }

    #[test]
    fn maps_locked_or_missing_secret_service_errors_cleanly_without_leaking_values() {
        let locked = LockedKeyringBackend;

        let read_err = get_secret_with(&locked, "llm:openai").unwrap_err();
        assert_eq!(read_err.code, ErrorCode::StorageError);
        assert!(read_err.message.contains("GNOME Keyring"));
        assert!(read_err
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("locked"));

        let secret_val = "sk-super-sensitive-token-9999";
        let write_err = set_secret_with(&locked, "llm:openai", secret_val).unwrap_err();
        assert_eq!(write_err.code, ErrorCode::StorageError);
        assert!(!write_err.message.contains(secret_val));
        assert!(!write_err
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains(secret_val));

        let del_err = delete_secret_with(&locked, "llm:openai").unwrap_err();
        assert_eq!(del_err.code, ErrorCode::StorageError);
        assert!(del_err
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("D-Bus"));
    }

    #[test]
    #[ignore = "requires a live Linux desktop Secret Service daemon (GNOME Keyring / KWallet)"]
    fn live_secret_service_roundtrip() {
        let account = "__lyrics_anywhere_selftest_l2__";
        let _ = delete_secret(account);

        set_secret(account, "test-secret-value-1").expect("write secret to live keyring");
        assert_eq!(
            get_secret(account)
                .expect("read secret from live keyring")
                .as_deref(),
            Some("test-secret-value-1")
        );

        set_secret(account, "test-secret-value-2").expect("overwrite secret in live keyring");
        assert_eq!(
            get_secret(account)
                .expect("read overwritten secret")
                .as_deref(),
            Some("test-secret-value-2")
        );

        delete_secret(account).expect("delete test secret from live keyring");
        assert_eq!(
            get_secret(account).expect("verify test secret removed"),
            None
        );
    }
}
