use std::convert::Infallible;
use std::fmt::Display;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::LazyLock;

use anyhow::{Result, bail};
use directories::ProjectDirs;
use iced::Theme;
use serde::{Deserialize, Serialize};
use serde_with::{DeserializeFromStr, FromInto, SerializeDisplay, serde_as};
use tracing::{debug, warn};

pub static PROJECT_DIRS: LazyLock<Option<ProjectDirs>> =
    LazyLock::new(|| ProjectDirs::from("de", "autumnal", "niketsu"));

/// Where the window's own config goes when it changes: the user's file
/// for niketsu, and wherever a test says for a test.
pub type IcedConfigSaver = fn(&IcedConfig) -> Result<()>;

#[serde_as]
#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct IcedConfig {
    #[serde_as(as = "FromInto<ThemeWrapper>")]
    pub theme: Theme,
    /// Ratio of the split between the chat pane and the side pane.
    #[serde(default = "default_pane_ratio")]
    pub pane_ratio: f32,
}

fn default_pane_ratio() -> f32 {
    0.5
}

impl Default for IcedConfig {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            pane_ratio: default_pane_ratio(),
        }
    }
}

impl IcedConfig {
    fn file_path() -> Result<PathBuf> {
        let path = PROJECT_DIRS.as_ref().map(|p| p.config_dir().to_path_buf());
        match path {
            Some(mut path) => {
                path.push("iced.toml");
                Ok(path)
            }
            None => bail!("Could not determine config dir"),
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
}

#[derive(SerializeDisplay, DeserializeFromStr, Debug, Clone)]
pub struct ThemeWrapper(pub Theme);

impl Default for ThemeWrapper {
    fn default() -> Self {
        Self(Theme::Dark)
    }
}

impl Display for ThemeWrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl From<Theme> for ThemeWrapper {
    fn from(value: Theme) -> Self {
        Self(value)
    }
}

impl From<ThemeWrapper> for Theme {
    fn from(value: ThemeWrapper) -> Self {
        value.0
    }
}

impl FromStr for ThemeWrapper {
    type Err = Infallible;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Ok(Theme::ALL
            .iter()
            .find(|t| t.to_string().eq(s))
            .cloned()
            .map(ThemeWrapper::from)
            .unwrap_or_else(|| Theme::Dark.into()))
    }
}
