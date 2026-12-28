//! Windows Credential Manager secret storage backed by `keyring`.

use keyring::{Entry, Error as KeyringError};
use lyrics_types::{CoreError, CoreResult, ErrorCode};

const SERVICE_NAME: &str = "LyricsAnywhere";

/// Retrieves a secret by account key from Windows Credential Manager.
pub fn get_secret(account: &str) -> CoreResult<Option<String>> {
    let entry = Entry::new(SERVICE_NAME, account).map_err(|err| {
        CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to open Windows Credential Manager entry: {err}"),
        )
    })?;

    match entry.get_password() {
        Ok(secret) => Ok(Some(secret)),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(err) => Err(CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to read secret from Windows Credential Manager: {err}"),
        )),
    }
}

/// Stores or overwrites a secret inside Windows Credential Manager.
pub fn set_secret(account: &str, value: &str) -> CoreResult<()> {
    if value.trim().is_empty() {
        return delete_secret(account);
    }

    let entry = Entry::new(SERVICE_NAME, account).map_err(|err| {
        CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to open Windows Credential Manager entry: {err}"),
        )
    })?;

    entry.set_password(value).map_err(|err| {
        CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to write secret to Windows Credential Manager: {err}"),
        )
    })
}

/// Deletes a secret entry from Windows Credential Manager if present.
pub fn delete_secret(account: &str) -> CoreResult<()> {
    let entry = Entry::new(SERVICE_NAME, account).map_err(|err| {
        CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to open Windows Credential Manager entry: {err}"),
        )
    })?;

    match entry.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(err) => Err(CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to delete secret from Windows Credential Manager: {err}"),
        )),
    }
}
