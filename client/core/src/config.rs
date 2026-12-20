use arcstr::ArcStr;
use multiaddr::PeerId;
use serde::{Deserialize, Serialize};
use serde_with::serde_as;

use crate::communicator::{EndpointInfo, Relay};
use crate::room::RoomName;

#[cfg(feature = "files")]
mod file;

#[cfg(feature = "files")]
pub use file::PasswordStore;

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
    /// and in the file only where there is none (see `Config::save_to`).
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

/// The nightly has a relay of its own, so that a relay it needs changed is
/// not the one everybody else uses. Set as it is built (`flake.nix`, and the
/// app's `build.gradle.kts`).
const BOOTSTRAP_RELAY: &str = match option_env!("NIKETSU_NIGHTLY") {
    Some(_) => "relay.nightly.niketsu.de",
    None => "relay.niketsu.de",
};

fn bootstrap_relay() -> String {
    BOOTSTRAP_RELAY.to_string()
}

/// A page reaches the relay over `wss`, through the server's TLS on 443.
const BOOTSTRAP_PORT: u16 = match cfg!(target_arch = "wasm32") {
    true => 443,
    false => 7766,
};

fn bootstrap_port() -> u16 {
    BOOTSTRAP_PORT
}

fn is_default_port(value: &u16) -> bool {
    *value == bootstrap_port()
}

fn is_default_relay(value: &String) -> bool {
    *value == bootstrap_relay()
}

impl Config {
    /// Where the configured room is reached.
    pub fn endpoint(&self) -> EndpointInfo {
        EndpointInfo {
            relay: Relay {
                name: self.relay.clone(),
                port: self.port,
                peer: self.peer_id,
            },
            room: self.room.clone(),
            password: self.password.clone(),
        }
    }

    /// Whether niketsu joins the configured room as it starts, without
    /// asking: what this run was told, or else the setting.
    pub fn joins_on_start(&self) -> bool {
        self.join_this_run.unwrap_or(self.auto_connect)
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

#[cfg(test)]
mod tests {
    use super::*;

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
