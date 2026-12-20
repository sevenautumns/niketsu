//! The themes a graphical front end offers: their names and their colours,
//! one for each [`Tone`](super::Tone) that has one, so that the window and
//! the app for a phone offer the same. What a front end makes of them for
//! what it draws, a picked row or a faint text, is its own. The TUI has
//! themes of its own, made for a terminal.
//!
//! They are the palettes that iced 0.14 comes with.

/// A theme, as the palette it is made of. A colour is `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub name: &'static str,
    pub background: u32,
    pub text: u32,
    pub accent: u32,
    pub good: u32,
    pub warning: u32,
    pub error: u32,
}

impl Theme {
    /// Every theme, in the order a list offers them.
    #[rustfmt::skip]
    pub const ALL: &'static [Theme] = &[
        Self::LIGHT,
        Self::DARK,
        theme("Dracula", [0x282A36, 0xF8F8F2, 0xBD93F9, 0x50FA7B, 0xF1FA8C, 0xFF5555]),
        theme("Nord", [0x2E3440, 0xECEFF4, 0x8FBCBB, 0xA3BE8C, 0xEBCB8B, 0xBF616A]),
        theme("Solarized Light", [0xFDF6E3, 0x657B83, 0x2AA198, 0x859900, 0xB58900, 0xDC322F]),
        theme("Solarized Dark", [0x002B36, 0x839496, 0x2AA198, 0x859900, 0xB58900, 0xDC322F]),
        theme("Gruvbox Light", [0xFBF1C7, 0x282828, 0x458588, 0x98971A, 0xD79921, 0xCC241D]),
        theme("Gruvbox Dark", [0x282828, 0xFBF1C7, 0x458588, 0x98971A, 0xD79921, 0xCC241D]),
        theme("Catppuccin Latte", [0xEFF1F5, 0x4C4F69, 0x1E66F5, 0x40A02B, 0xDF8E1D, 0xD20F39]),
        theme("Catppuccin Frappé", [0x303446, 0xC6D0F5, 0x8CAAEE, 0xA6D189, 0xE5C890, 0xE78284]),
        theme("Catppuccin Macchiato", [0x24273A, 0xCAD3F5, 0x8AADF4, 0xA6DA95, 0xEED49F, 0xED8796]),
        theme("Catppuccin Mocha", [0x1E1E2E, 0xCDD6F4, 0x89B4FA, 0xA6E3A1, 0xF9E2AF, 0xF38BA8]),
        theme("Tokyo Night", [0x1A1B26, 0x9AA5CE, 0x2AC3DE, 0x9ECE6A, 0xE0AF68, 0xF7768E]),
        theme("Tokyo Night Storm", [0x24283B, 0x9AA5CE, 0x2AC3DE, 0x9ECE6A, 0xE0AF68, 0xF7768E]),
        theme("Tokyo Night Light", [0xD5D6DB, 0x565A6E, 0x166775, 0x485E30, 0x8F5E15, 0x8C4351]),
        theme("Kanagawa Wave", [0x1F1F28, 0xDCD7BA, 0x7FB4CA, 0x76946A, 0xFF9E3B, 0xC34043]),
        theme("Kanagawa Dragon", [0x181616, 0xC5C9C5, 0x223249, 0x8A9A7B, 0xFF9E3B, 0xC4746E]),
        theme("Kanagawa Lotus", [0xF2ECBC, 0x545464, 0x4D699B, 0x6F894E, 0xE98A00, 0xC84053]),
        theme("Moonfly", [0x080808, 0xBDBDBD, 0x80A0FF, 0x8CC85F, 0xE3C78A, 0xFF5454]),
        theme("Nightfly", [0x011627, 0xBDC1C6, 0x82AAFF, 0xA1CD5E, 0xE3D18A, 0xFC514E]),
        theme("Oxocarbon", [0x232323, 0xD0D0D0, 0x00B4FF, 0x00C15A, 0xBE95FF, 0xF62D0F]),
        theme("Ferra", [0x2B292D, 0xFECDB2, 0xD1D1E0, 0xB1B695, 0xF5D76E, 0xE06B75]),
    ];

    /// What a system that is set to light looks like, and one set to dark.
    pub const LIGHT: Theme = theme(
        "Light",
        [0xFFFFFF, 0x000000, 0x5865F2, 0x12664F, 0xB77E33, 0xC3423F],
    );
    pub const DARK: Theme = theme(
        "Dark",
        [0x2B2D31, 0xE6E6E6, 0x5865F2, 0x12664F, 0xFFC14E, 0xC3423F],
    );

    /// The choice of [`LIGHT`](Self::LIGHT) or [`DARK`](Self::DARK) as the
    /// system is set, where a front end offers it.
    pub const SAME_AS_SYSTEM: &'static str = "Same as the system";

    /// The theme of this name.
    pub fn named(name: &str) -> Option<Theme> {
        Self::ALL.iter().find(|theme| theme.name == name).copied()
    }
}

/// A theme of its background, text, accent, good, warning and error.
const fn theme(name: &'static str, colours: [u32; 6]) -> Theme {
    let [background, text, accent, good, warning, error] = colours;
    Theme {
        name,
        background,
        text,
        accent,
        good,
        warning,
        error,
    }
}
