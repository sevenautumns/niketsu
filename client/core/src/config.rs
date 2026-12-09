mod keyring;

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use arcstr::ArcStr;
pub use keyring::{Keyring, PasswordStore};
use multiaddr::{Multiaddr, PeerId, Protocol};
use serde::{Deserialize, Serialize};
use serde_with::serde_as;
use tracing::{debug, warn};

use crate::PROJECT_DIRS;
use crate::communicator::EndpointInfo;
use crate::room::RoomName;

#[serde_as]
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Config {
    #[serde(default = "get_username")]
    pub username: ArcStr,
    #[serde(default)]
    pub media_dirs: Vec<String>,
    #[serde(default = "bootstrap_relay", skip_serializing_if = "is_default_relay")]
    pub relay: String,
    #[serde(default = "bootstrap_port", skip_serializing_if = "is_default_port")]
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_id: Option<PeerId>,
    #[serde(default)]
    pub room: RoomName,
    /// The password of the room. It is kept in the keyring of the system,
    /// and in the file only where there is none (see [`Config::save_to`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password: String,
    #[serde(default)]
    pub auto_connect: bool,
    #[serde(default)]
    pub auto_share: bool,
    /// What this run of niketsu was told about joining on start, in place
    /// of `auto_connect`: the command line's word. It holds until niketsu
    /// ends and is never written to the file.
    #[serde(skip)]
    pub join_this_run: Option<bool>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            relay: bootstrap_relay(),
            port: bootstrap_port(),
            peer_id: Default::default(),
            username: Default::default(),
            media_dirs: Default::default(),
            room: Default::default(),
            password: Default::default(),
            auto_connect: Default::default(),
            auto_share: Default::default(),
            join_this_run: None,
        }
    }
}

fn get_username() -> ArcStr {
    whoami::username()
        .unwrap_or_else(|_| "unknown".into())
        .into()
}

fn bootstrap_relay() -> String {
    "autumnal.de".to_string()
}

fn bootstrap_port() -> u16 {
    7766
}

fn is_default_port(value: &u16) -> bool {
    *value == bootstrap_port()
}

fn is_default_relay(value: &String) -> bool {
    *value == bootstrap_relay()
}

impl Config {
    fn file_path() -> Result<PathBuf> {
        let path = PROJECT_DIRS.as_ref().map(|p| p.config_dir().to_path_buf());
        match path {
            Some(mut path) => {
                path.push("config.toml");
                Ok(path)
            }
            None => bail!("Could not determine config dir"),
        }
    }

    pub fn addr(&self) -> Multiaddr {
        if let Some(peer_id) = self.peer_id {
            Multiaddr::empty()
                .with(Protocol::Dns(self.relay.as_str().into()))
                .with(Protocol::Udp(self.port))
                .with(Protocol::QuicV1)
                .with_p2p(peer_id)
                .unwrap_or_else(|a| a)
        } else {
            Multiaddr::empty()
                .with(Protocol::Dns(self.relay.as_str().into()))
                .with(Protocol::Udp(self.port))
                .with(Protocol::QuicV1)
        }
    }

    /// Where the configured room is reached.
    pub fn endpoint(&self) -> EndpointInfo {
        EndpointInfo {
            addr: self.addr(),
            room: self.room.clone(),
            password: self.password.clone(),
        }
    }

    pub fn load() -> Result<Self> {
        Self::load_from(&Self::file_path()?, Keyring::system())
    }

    /// Reads the config at `path` and its room password from `keyring`.
    ///
    /// A password the file holds (written by a niketsu before the keyring,
    /// or by a run that had none) is moved over: kept in `keyring`, then
    /// taken out of the file. Where `keyring` does not take it, the file is
    /// left as it was.
    pub fn load_from(path: &Path, keyring: &impl PasswordStore) -> Result<Self> {
        debug!(?path, "load config");
        let content = std::fs::read_to_string(path)?;
        let mut config: Self = toml::from_str(&content)?;
        let account = account(path);
        if !config.password.is_empty() {
            match keyring.set(&account, &config.password) {
                Ok(()) => {
                    if let Err(error) = config.write(path, Password::Kept) {
                        warn!(%error, "the room password is kept, and still in the config");
                    }
                }
                Err(error) => debug!(%error, "the room password stays in the config"),
            }
        } else {
            match keyring.get(&account) {
                Ok(password) => config.password = password.unwrap_or_default(),
                Err(error) => debug!(%error, "no room password from the keyring"),
            }
        }
        Ok(config)
    }

    pub fn load_or_default() -> Self {
        Self::load().unwrap_or_else(|error| {
            warn!(%error, "no config loaded");
            Default::default()
        })
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&Self::file_path()?, Keyring::system())
    }

    /// Writes the config to `path` and keeps its room password in
    /// `keyring`. Where `keyring` does not take the password, the file
    /// holds it, so that it is not lost. No password forgets the one kept.
    pub fn save_to(&self, path: &Path, keyring: &impl PasswordStore) -> Result<()> {
        debug!(?path, "save config");
        let account = account(path);
        let password = if self.password.is_empty() {
            if let Err(error) = keyring.delete(&account) {
                debug!(%error, "no room password to forget in the keyring");
            }
            Password::Kept
        } else {
            match keyring.set(&account, &self.password) {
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

    /// Whether niketsu joins the configured room as it starts, without
    /// asking: what this run was told, or else the setting.
    pub fn joins_on_start(&self) -> bool {
        self.join_this_run.unwrap_or(self.auto_connect)
    }

    pub fn with_defaults(&mut self) {
        self.relay = bootstrap_relay();
        self.port = bootstrap_port();
    }

    /// Sets the settings back to what niketsu starts with: the relay, its
    /// port and the two switches. Who the user is, the room they join and
    /// their library folders are not settings with a default, and stay.
    pub fn restore_defaults(&mut self) {
        let defaults = Self::default();
        self.relay = defaults.relay;
        self.port = defaults.port;
        self.auto_connect = defaults.auto_connect;
        self.auto_share = defaults.auto_share;
    }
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

    use super::*;

    /// The keyring of a test: a map, never the user's.
    #[derive(Default)]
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

    #[test]
    fn restoring_defaults_keeps_the_user_the_room_and_the_library_folders() {
        let mut config = Config {
            username: "alice".into(),
            media_dirs: vec!["/videos".to_string()],
            relay: "example.org".to_string(),
            port: 1234,
            peer_id: None,
            room: "lounge".into(),
            password: "secret".to_string(),
            auto_connect: true,
            auto_share: true,
            join_this_run: None,
        };

        config.restore_defaults();

        let expected = Config {
            username: "alice".into(),
            media_dirs: vec!["/videos".to_string()],
            room: "lounge".into(),
            password: "secret".to_string(),
            ..Default::default()
        };
        assert_eq!(config, expected);
    }

    #[test]
    fn what_a_run_is_told_about_joining_holds_for_it_and_is_not_written() {
        let setting = |auto_connect| Config {
            auto_connect,
            ..Default::default()
        };
        assert!(setting(true).joins_on_start());
        assert!(!setting(false).joins_on_start());

        for (auto_connect, told) in [(false, true), (true, false)] {
            let config = Config {
                join_this_run: Some(told),
                ..setting(auto_connect)
            };
            assert_eq!(config.joins_on_start(), told);

            let written = toml::to_string(&config).unwrap();
            let read: Config = toml::from_str(&written).unwrap();
            assert_eq!(read, setting(auto_connect), "{written}");
        }
    }
}
