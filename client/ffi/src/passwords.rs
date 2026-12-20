//! Where an app keeps the password of the room.

use std::fmt;
use std::sync::Arc;

use anyhow::{Context, Result};
use niketsu::config::PasswordStore;

/// Why a password could not be kept or had.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum PasswordError {
    #[error("{reason}")]
    Failed { reason: String },
}

impl From<uniffi::UnexpectedUniFFICallbackError> for PasswordError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        let reason = error.reason;
        Self::Failed { reason }
    }
}

/// The safe place of the platform for a password: Android's Keystore, the
/// Keychain of iOS.
#[uniffi::export(with_foreign)]
pub trait Passwords: Send + Sync {
    /// The password kept for `account`, if one is.
    fn get(&self, account: String) -> Result<Option<String>, PasswordError>;
    fn set(&self, account: String, password: String) -> Result<(), PasswordError>;
    /// Forgets the password of `account`. One that is not kept is no error.
    fn delete(&self, account: String) -> Result<(), PasswordError>;
}

/// An app's place for passwords as core knows one. Without one every call
/// fails, and the password stays in the config.
pub(crate) struct AppPasswords(pub(crate) Option<Arc<dyn Passwords>>);

impl fmt::Debug for AppPasswords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppPasswords").finish_non_exhaustive()
    }
}

impl AppPasswords {
    fn kept(&self) -> Result<&dyn Passwords> {
        self.0
            .as_deref()
            .context("the app has no place for passwords")
    }
}

impl PasswordStore for AppPasswords {
    fn get(&self, account: &str) -> Result<Option<String>> {
        Ok(self.kept()?.get(account.to_string())?)
    }

    fn set(&self, account: &str, password: &str) -> Result<()> {
        Ok(self
            .kept()?
            .set(account.to_string(), password.to_string())?)
    }

    fn delete(&self, account: &str) -> Result<()> {
        Ok(self.kept()?.delete(account.to_string())?)
    }
}
