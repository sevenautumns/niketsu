use std::path::PathBuf;

use anyhow::{Result, bail};
use arcstr::ArcStr;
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
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub auto_connect: bool,
    #[serde(default)]
    pub auto_share: bool,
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
        debug!("load config");
        let path = Self::file_path()?;
        let content = std::fs::read_to_string(path)?;
        Ok(toml::from_str(&content)?)
    }

    pub fn load_or_default() -> Self {
        Self::load().unwrap_or_else(|error| {
            warn!(%error, "no config loaded");
            Default::default()
        })
    }

    pub fn save(&self) -> Result<()> {
        debug!("save config");
        let path = Self::file_path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(std::fs::write(path, toml::to_string(self)?)?)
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
}
