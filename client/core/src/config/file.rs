//! The config as a file, and the room password beside it.

use std::path::Path;

use anyhow::Result;
use tracing::{debug, warn};

use super::Config;

impl Config {
    /// Reads the config at `path` and its room password from `passwords`.
    ///
    /// A password the file holds (written by a niketsu before the keyring,
    /// or by a run that had none) is moved over: kept in `passwords`, then
    /// taken out of the file. Where `passwords` does not take it, the file is
    /// left as it was.
    pub fn load_from(path: &Path, passwords: &dyn PasswordStore) -> Result<Self> {
        debug!(?path, "load config");
        let content = std::fs::read_to_string(path)?;
        let mut config: Self = toml::from_str(&content)?;
        let account = account(path);
        if !config.password.is_empty() {
            match passwords.set(&account, &config.password) {
                Ok(()) => {
                    if let Err(error) = config.write(path, Password::Kept) {
                        warn!(%error, "the room password is kept, and still in the config");
                    }
                }
                Err(error) => debug!(%error, "the room password stays in the config"),
            }
        } else {
            match passwords.get(&account) {
                Ok(password) => config.password = password.unwrap_or_default(),
                Err(error) => debug!(%error, "no room password from the keyring"),
            }
        }
        Ok(config)
    }

    /// Writes the config to `path` and keeps its room password in
    /// `passwords`. Where `passwords` does not take the password, the file
    /// holds it, so that it is not lost. No password forgets the one kept.
    pub fn save_to(&self, path: &Path, passwords: &dyn PasswordStore) -> Result<()> {
        debug!(?path, "save config");
        let account = account(path);
        let password = if self.password.is_empty() {
            if let Err(error) = passwords.delete(&account) {
                debug!(%error, "no room password to forget in the keyring");
            }
            Password::Kept
        } else {
            match passwords.set(&account, &self.password) {
                Ok(()) => Password::Kept,
                Err(error) => {
                    warn!(%error, "the room password is kept in the config");
                    Password::InFile
                }
            }
        };
        self.write(path, password)
    }

    fn write(&self, path: &Path, password: Password) -> Result<()> {
        let written = match password {
            Password::Kept => Self {
                password: String::new(),
                ..self.clone()
            },
            Password::InFile => self.clone(),
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(std::fs::write(path, toml::to_string(&written)?)?)
    }
}

/// What keeps the room password out of `config.toml`: the keyring of the
/// system. Where there is none, every call fails, and the password stays in
/// the file.
pub trait PasswordStore: std::fmt::Debug + Send {
    /// The password kept for `account`, `None` if none is.
    fn get(&self, account: &str) -> Result<Option<String>>;
    /// Keeps `password` for `account`, in place of one kept before.
    fn set(&self, account: &str, password: &str) -> Result<()>;
    /// Forgets the password of `account`. One that is not kept is no error.
    fn delete(&self, account: &str) -> Result<()>;
}

/// Whether the file holds the room password: only where the keyring does
/// not.
enum Password {
    Kept,
    InFile,
}

/// The keyring's name for the room password of the config at `path`.
///
/// One config holds one room, and so one password: its entry is the
/// config's. Two configs on one machine (one run with another
/// `XDG_CONFIG_HOME`, two clients tried side by side) keep two passwords,
/// and neither overwrites the other's.
fn account(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;

    use anyhow::bail;

    use super::*;

    /// The keyring of a test: a map, never the user's.
    #[derive(Debug, Default)]
    struct Kept(RefCell<HashMap<String, String>>);

    impl Kept {
        fn holding(path: &Path, password: &str) -> Self {
            let kept = Self::default();
            kept.set(&account(path), password).unwrap();
            kept
        }

        fn password(&self, path: &Path) -> Option<String> {
            self.0.borrow().get(&account(path)).cloned()
        }
    }

    impl PasswordStore for Kept {
        fn get(&self, account: &str) -> Result<Option<String>> {
            Ok(self.0.borrow().get(account).cloned())
        }

        fn set(&self, account: &str, password: &str) -> Result<()> {
            let mut kept = self.0.borrow_mut();
            kept.insert(account.to_string(), password.to_string());
            Ok(())
        }

        fn delete(&self, account: &str) -> Result<()> {
            self.0.borrow_mut().remove(account);
            Ok(())
        }
    }

    /// A system without a keyring: nothing is kept.
    #[derive(Debug)]
    struct NoKeyring;

    impl PasswordStore for NoKeyring {
        fn get(&self, _: &str) -> Result<Option<String>> {
            bail!("there is no keyring")
        }

        fn set(&self, _: &str, _: &str) -> Result<()> {
            bail!("there is no keyring")
        }

        fn delete(&self, _: &str) -> Result<()> {
            bail!("there is no keyring")
        }
    }

    fn in_room(password: &str) -> Config {
        Config {
            username: "alice".into(),
            room: "lounge".into(),
            password: password.to_string(),
            ..Default::default()
        }
    }

    /// A config file in a folder of its own, gone with the test.
    fn file() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("niketsu").join("config.toml");
        (dir, path)
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn the_password_is_kept_in_the_keyring_and_found_again() {
        let (_dir, path) = file();
        let keyring = Kept::default();
        let config = in_room("secret");

        config.save_to(&path, &keyring).unwrap();

        assert_eq!(keyring.password(&path).as_deref(), Some("secret"));
        let written = read(&path);
        assert!(!written.contains("password"), "{written}");
        assert!(written.contains("lounge"), "{written}");
        assert_eq!(Config::load_from(&path, &keyring).unwrap(), config);
    }

    #[test]
    fn without_a_keyring_the_password_is_in_the_file() {
        let (_dir, path) = file();
        let config = in_room("secret");

        config.save_to(&path, &NoKeyring).unwrap();

        let written = read(&path);
        assert!(written.contains(r#"password = "secret""#), "{written}");
        assert_eq!(Config::load_from(&path, &NoKeyring).unwrap(), config);
    }

    #[test]
    fn a_password_in_the_file_moves_to_the_keyring_once() {
        let (_dir, path) = file();
        // as a niketsu before the keyring wrote it
        write_without_keyring(&path, &in_room("secret"));
        let keyring = Kept::default();

        let loaded = Config::load_from(&path, &keyring).unwrap();

        assert_eq!(loaded, in_room("secret"));
        assert_eq!(keyring.password(&path).as_deref(), Some("secret"));
        let written = read(&path);
        assert!(!written.contains("secret"), "{written}");
        assert_eq!(Config::load_from(&path, &keyring).unwrap(), loaded);
    }

    #[test]
    fn a_password_that_cannot_move_leaves_the_file_as_it_was() {
        let (_dir, path) = file();
        let before = "# mine\nusername = \"alice\"\nroom = \"lounge\"\npassword = \"secret\"\n";
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, before).unwrap();

        let loaded = Config::load_from(&path, &NoKeyring).unwrap();

        assert_eq!(loaded, in_room("secret"));
        assert_eq!(read(&path), before);
    }

    #[test]
    fn a_password_in_the_file_is_the_one_that_holds() {
        let (_dir, path) = file();
        write_without_keyring(&path, &in_room("typed by hand"));
        let keyring = Kept::holding(&path, "older");

        let loaded = Config::load_from(&path, &keyring).unwrap();

        assert_eq!(loaded.password, "typed by hand");
        assert_eq!(keyring.password(&path).as_deref(), Some("typed by hand"));
    }

    #[test]
    fn no_password_forgets_the_one_kept() {
        let (_dir, path) = file();
        let keyring = Kept::holding(&path, "secret");

        in_room("").save_to(&path, &keyring).unwrap();

        assert_eq!(keyring.password(&path), None);
        assert_eq!(Config::load_from(&path, &keyring).unwrap(), in_room(""));
    }

    #[test]
    fn two_configs_keep_two_passwords() {
        let (_one, first) = file();
        let (_two, second) = file();
        let keyring = Kept::default();

        in_room("first").save_to(&first, &keyring).unwrap();
        in_room("second").save_to(&second, &keyring).unwrap();

        assert_eq!(
            Config::load_from(&first, &keyring).unwrap().password,
            "first"
        );
        assert_eq!(
            Config::load_from(&second, &keyring).unwrap().password,
            "second"
        );
    }

    /// Writes `config` where no keyring is, as a niketsu before the
    /// keyring did: the password in the file.
    fn write_without_keyring(path: &Path, config: &Config) {
        config.save_to(path, &NoKeyring).unwrap();
    }
}
