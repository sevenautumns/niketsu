//! Where the room password is kept: in the keyring of the system, where
//! there is one.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use anyhow::{Context, Result};
use keyring_core::{CredentialStore, Entry, Error};
use tracing::warn;

/// What keeps the room password out of `config.toml`: the keyring of the
/// system in the program ([`Keyring::system`]), a map in a test, so that no
/// test reads or writes the user's keyring.
pub trait PasswordStore {
    /// The password kept for `account`, `None` if none is.
    fn get(&self, account: &str) -> Result<Option<String>>;
    /// Keeps `password` for `account`, in place of one kept before.
    fn set(&self, account: &str, password: &str) -> Result<()>;
    /// Forgets the password of `account`. One that is not kept is no error.
    fn delete(&self, account: &str) -> Result<()>;
}

/// The service each entry of niketsu's is filed under.
const SERVICE: &str = "niketsu";

/// The keyring of the system: the Secret Service on Linux and the BSDs, the
/// Keychain on macOS, the Credential Manager on Windows. Where none can be
/// reached, every call fails, and the password stays in the file.
///
/// Each call blocks until the keyring answers, which is at once unless the
/// keyring is locked: then the system asks the user to unlock it.
pub struct Keyring {
    store: Option<Arc<CredentialStore>>,
    /// What this run knows the keyring to hold, by account: a save that
    /// leaves the password as it was does not ask the keyring again.
    known: Mutex<HashMap<String, Option<String>>>,
}

impl Keyring {
    /// The keyring of the system, reached once a run.
    pub fn system() -> &'static Self {
        static SYSTEM: LazyLock<Keyring> = LazyLock::new(Keyring::connect);
        &SYSTEM
    }

    fn connect() -> Self {
        let store = system_store()
            .inspect_err(
                |error| warn!(%error, "no keyring: the room password is kept in the config"),
            )
            .ok();
        Self {
            store,
            known: Mutex::default(),
        }
    }

    fn entry(&self, account: &str) -> Result<Entry> {
        let store = self.store.as_ref().context("there is no keyring")?;
        Ok(store.build(SERVICE, account, None)?)
    }

    fn known(&self, account: &str) -> Option<Option<String>> {
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.get(account).cloned()
    }

    fn learn(&self, account: &str, password: Option<String>) {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.insert(account.to_string(), password);
    }
}

impl PasswordStore for Keyring {
    fn get(&self, account: &str) -> Result<Option<String>> {
        if let Some(password) = self.known(account) {
            return Ok(password);
        }
        let password = match self.entry(account)?.get_password() {
            Ok(password) => Some(password),
            Err(Error::NoEntry) => None,
            Err(error) => return Err(error.into()),
        };
        self.learn(account, password.clone());
        Ok(password)
    }

    fn set(&self, account: &str, password: &str) -> Result<()> {
        if self.known(account).flatten().as_deref() == Some(password) {
            return Ok(());
        }
        self.entry(account)?.set_password(password)?;
        self.learn(account, Some(password.to_string()));
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<()> {
        if self.known(account) == Some(None) {
            return Ok(());
        }
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => {}
            Err(error) => return Err(error.into()),
        }
        self.learn(account, None);
        Ok(())
    }
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
fn system_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

#[cfg(target_os = "macos")]
fn system_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(target_os = "windows")]
fn system_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(not(any(
    all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    ),
    target_os = "macos",
    target_os = "windows"
)))]
fn system_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Err(Error::NoDefaultStore)
}
