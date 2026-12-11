use niketsu_core::ui::Tone;
use ratatui::style::{Color, Modifier, Style};
use serde_with::{DeserializeFromStr, SerializeDisplay};
use strum::{Display, EnumIter, EnumString, IntoEnumIterator};

pub trait ThemedWidget {
    fn set_state(&mut self, state: ThemeState) {
        self.theme().set_state(state);
    }
    fn set_theme(&mut self, theme: Theme) {
        self.theme().set_theme(theme);
    }
    fn theme(&mut self) -> &mut ThemeWrapper;
}

/// The cursor of a list, in front of the row it is on. Never the mark of
/// the playing video: both can be on one row.
pub const CURSOR: &str = "> ";

/// The colours of the TUI. A widget asks for the style of a [`Tone`] and of
/// what the user's place on the screen looks like; no colour has a name
/// outside this file (`client/ui/DESIGN.md` §5).
#[derive(Clone, Copy, Debug, Default)]
pub struct Theme {
    bg: Color,
    /// `Tone::Normal`.
    fg: Color,
    muted: Color,
    accent: Color,
    good: Color,
    warning: Color,
    error: Color,
    /// Behind the row under the cursor, and behind a selection.
    cursor_bg: Color,
}

const fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color::Rgb(red, green, blue)
}

//TODO: check if these themes are approximately correct
impl Theme {
    /// The colours of the terminal itself.
    pub const NIKETSU: Self = Self {
        bg: Color::Reset,
        fg: Color::White,
        muted: Color::DarkGray,
        accent: Color::Magenta,
        good: Color::Green,
        warning: Color::Yellow,
        error: Color::Red,
        // a dark grey of the terminal's 256 colours: of its own sixteen none
        // is sure to show beside its background and to leave the accent
        // readable on it (its bright black is the brightest of greys in some)
        cursor_bg: Color::Indexed(237),
    };

    pub const DRACULA: Self = Self {
        bg: rgb(40, 42, 54),
        fg: rgb(248, 248, 242),
        muted: rgb(98, 114, 164),
        accent: rgb(255, 121, 198),
        good: rgb(80, 250, 123),
        warning: rgb(255, 184, 108),
        error: rgb(255, 85, 85),
        cursor_bg: rgb(68, 71, 90),
    };

    pub const GRUVBOX_DARK: Self = Self {
        bg: rgb(29, 32, 33),
        fg: rgb(235, 219, 178),
        muted: rgb(146, 131, 116),
        accent: rgb(250, 189, 47),
        good: rgb(184, 187, 38),
        warning: rgb(254, 128, 25),
        error: rgb(251, 73, 52),
        cursor_bg: rgb(50, 48, 47),
    };

    pub const CATPPUCCIN_FRAPPE: Self = Self {
        bg: rgb(48, 52, 70),
        fg: rgb(198, 208, 245),
        muted: rgb(131, 139, 167),
        accent: rgb(202, 158, 230),
        good: rgb(166, 209, 137),
        warning: rgb(229, 200, 144),
        error: rgb(231, 130, 132),
        cursor_bg: rgb(65, 69, 89),
    };

    pub const TOKYO_NIGHT: Self = Self {
        bg: rgb(26, 27, 38),
        fg: rgb(192, 202, 245),
        muted: rgb(86, 95, 137),
        accent: rgb(122, 162, 247),
        good: rgb(158, 206, 106),
        warning: rgb(224, 175, 104),
        error: rgb(247, 118, 142),
        cursor_bg: rgb(41, 46, 66),
    };

    pub const NORD: Self = Self {
        bg: rgb(46, 52, 64),
        fg: rgb(216, 222, 233),
        muted: rgb(97, 110, 136),
        accent: rgb(136, 192, 208),
        good: rgb(163, 190, 140),
        warning: rgb(235, 203, 139),
        error: rgb(191, 97, 106),
        cursor_bg: rgb(59, 66, 82),
    };

    pub const OXOCARBON_DARK: Self = Self {
        bg: rgb(22, 22, 22),
        fg: rgb(244, 244, 244),
        muted: rgb(111, 111, 111),
        accent: rgb(15, 98, 254),
        good: rgb(66, 190, 101),
        warning: rgb(241, 194, 27),
        error: rgb(250, 77, 86),
        cursor_bg: rgb(38, 38, 38),
    };

    pub const LIGHT: Self = Self {
        bg: rgb(255, 255, 255),
        fg: rgb(0, 0, 0),
        muted: rgb(120, 120, 120),
        accent: rgb(94, 124, 226),
        good: rgb(26, 127, 55),
        warning: rgb(154, 103, 0),
        error: rgb(207, 34, 46),
        cursor_bg: rgb(245, 245, 245),
    };

    pub const DARK: Self = Self {
        bg: rgb(32, 34, 37),
        fg: rgb(230, 230, 230),
        muted: rgb(140, 144, 150),
        accent: rgb(94, 124, 226),
        good: rgb(106, 190, 120),
        warning: rgb(229, 192, 123),
        error: rgb(224, 108, 117),
        cursor_bg: rgb(42, 44, 47),
    };

    pub const SOLARIZED_LIGHT: Self = Self {
        bg: rgb(253, 246, 227),
        fg: rgb(101, 123, 131),
        muted: rgb(147, 161, 161),
        accent: rgb(42, 161, 152),
        good: rgb(133, 153, 0),
        warning: rgb(181, 137, 0),
        error: rgb(220, 50, 47),
        cursor_bg: rgb(238, 232, 213),
    };

    pub const SOLARIZED_DARK: Self = Self {
        bg: rgb(0, 43, 54),
        fg: rgb(131, 148, 150),
        muted: rgb(88, 110, 117),
        accent: rgb(42, 161, 152),
        good: rgb(133, 153, 0),
        warning: rgb(181, 137, 0),
        error: rgb(220, 50, 47),
        cursor_bg: rgb(7, 54, 66),
    };

    pub const GRUVBOX_LIGHT: Self = Self {
        bg: rgb(251, 241, 199),
        fg: rgb(40, 40, 40),
        muted: rgb(124, 111, 100),
        accent: rgb(69, 133, 136),
        good: rgb(121, 116, 14),
        warning: rgb(181, 118, 20),
        error: rgb(157, 0, 6),
        cursor_bg: rgb(235, 219, 178),
    };

    pub const KANAGAWA_WAVE: Self = Self {
        bg: rgb(31, 31, 40),
        fg: rgb(220, 215, 186),
        muted: rgb(114, 113, 105),
        accent: rgb(126, 156, 216),
        good: rgb(152, 187, 108),
        warning: rgb(230, 195, 132),
        error: rgb(255, 93, 98),
        cursor_bg: rgb(34, 50, 73),
    };

    pub const ATSUI: Self = Self {
        bg: rgb(34, 20, 12),
        fg: rgb(199, 90, 36),
        muted: rgb(128, 70, 45),
        accent: rgb(222, 184, 135),
        good: rgb(150, 170, 70),
        warning: rgb(255, 200, 60),
        error: rgb(240, 40, 60),
        cursor_bg: rgb(55, 30, 20),
    };

    pub const AUTUMN: Self = Self {
        bg: rgb(52, 34, 23),
        fg: rgb(136, 99, 65),
        muted: rgb(100, 75, 55),
        accent: rgb(190, 165, 130),
        good: rgb(140, 150, 80),
        warning: rgb(215, 165, 60),
        error: rgb(200, 70, 50),
        cursor_bg: rgb(80, 55, 40),
    };

    /// The colour of text that means `tone`.
    fn colour(self, tone: Tone) -> Color {
        match tone {
            Tone::Normal => self.fg,
            Tone::Muted => self.muted,
            Tone::Accent => self.accent,
            Tone::Good => self.good,
            Tone::Warning => self.warning,
            Tone::Error => self.error,
        }
    }

    /// Text that means `tone`.
    pub fn tone(self, tone: Tone) -> Style {
        Style::default().bg(self.bg).fg(self.colour(tone))
    }

    /// Text that means nothing special, and the ground everything is
    /// drawn on.
    pub fn base(self) -> Style {
        self.tone(Tone::Normal)
    }

    /// Where the user is, said louder than by the accent alone: the title
    /// of what they are inside, the field of a form they are on.
    pub fn here(self) -> Style {
        self.tone(Tone::Accent).add_modifier(Modifier::BOLD)
    }

    /// The row under the cursor of a list, and the rows of a selection.
    pub fn cursor(self) -> Style {
        self.here().bg(self.cursor_bg)
    }

    /// A mark of `tone` on the cursor's ground, so that it keeps its
    /// meaning on a row the cursor is on.
    pub fn on_cursor(self, tone: Tone) -> Style {
        self.cursor().fg(self.colour(tone))
    }

    /// The row under the cursor of a list that does not have the keyboard
    /// while a list beside it does: on the ground of the cursor, but in
    /// the tone of text, so that the cursor that moves is the other.
    pub fn resting_cursor(self) -> Style {
        self.base().bg(self.cursor_bg)
    }

    /// The cursor of a text field that is typed into.
    pub fn text_cursor(self) -> Style {
        self.tone(Tone::Accent).add_modifier(Modifier::REVERSED)
    }

    /// The border of a pane, by where the focus is.
    pub fn border(self, state: ThemeState) -> Style {
        match state {
            ThemeState::Unfocused => self.base(),
            ThemeState::Focused | ThemeState::Entered => self.tone(Tone::Accent),
        }
    }

    /// The title of a pane, by where the focus is.
    pub fn title(self, state: ThemeState) -> Style {
        match state {
            ThemeState::Unfocused => self.base(),
            ThemeState::Focused => self.tone(Tone::Accent),
            ThemeState::Entered => self.here(),
        }
    }
}

/// A theme by its name, as the settings show it and `ratatui.toml` keeps
/// it. The themes are in the order the settings step through them.
#[derive(
    SerializeDisplay,
    DeserializeFromStr,
    EnumIter,
    EnumString,
    Clone,
    Default,
    Debug,
    Display,
    PartialEq,
    Eq,
)]
pub enum ThemeSelection {
    #[default]
    Niketsu,
    Light,
    Dark,
    Dracula,
    #[strum(serialize = "Gruvbox Light")]
    GruvboxLight,
    #[strum(serialize = "Gruvbox Dark")]
    GruvboxDark,
    #[strum(serialize = "Solarized Light")]
    SolarizedLight,
    #[strum(serialize = "Solarized Dark")]
    SolarizedDark,
    /// Read under the name it was saved with while that was misspelt, too.
    #[strum(to_string = "Catppuccin Frappe", serialize = "Catpuccin Frappe")]
    CatppuccinFrappe,
    #[strum(serialize = "Tokyo Night")]
    TokyoNight,
    Nord,
    #[strum(serialize = "Oxocarbon Dark")]
    OxocarbonDark,
    #[strum(serialize = "Kanagawa Wave")]
    KanagawaWave,
    Autumn,
    Atsui,
}

impl From<ThemeSelection> for Theme {
    fn from(value: ThemeSelection) -> Self {
        value.theme()
    }
}

impl ThemeSelection {
    pub const fn theme(&self) -> Theme {
        match self {
            ThemeSelection::Dark => Theme::DARK,
            ThemeSelection::Dracula => Theme::DRACULA,
            ThemeSelection::GruvboxDark => Theme::GRUVBOX_DARK,
            ThemeSelection::Niketsu => Theme::NIKETSU,
            ThemeSelection::Light => Theme::LIGHT,
            ThemeSelection::SolarizedDark => Theme::SOLARIZED_DARK,
            ThemeSelection::SolarizedLight => Theme::SOLARIZED_LIGHT,
            ThemeSelection::GruvboxLight => Theme::GRUVBOX_LIGHT,
            ThemeSelection::CatppuccinFrappe => Theme::CATPPUCCIN_FRAPPE,
            ThemeSelection::TokyoNight => Theme::TOKYO_NIGHT,
            ThemeSelection::Nord => Theme::NORD,
            ThemeSelection::OxocarbonDark => Theme::OXOCARBON_DARK,
            ThemeSelection::KanagawaWave => Theme::KANAGAWA_WAVE,
            ThemeSelection::Autumn => Theme::AUTUMN,
            ThemeSelection::Atsui => Theme::ATSUI,
        }
    }

    /// The theme after this one; after the last one, the first.
    pub fn next(&self) -> ThemeSelection {
        Self::after(self, Self::iter())
    }

    /// The theme before this one; before the first one, the last.
    pub fn previous(&self) -> ThemeSelection {
        Self::after(self, Self::iter().rev())
    }

    /// What follows `theme` in `themes`, taken as a circle.
    fn after(theme: &Self, themes: impl Iterator<Item = Self> + Clone) -> Self {
        let mut from_it = themes.cycle().skip_while(|other| other != theme);
        from_it.nth(1).unwrap_or_default()
    }
}

/// Where the focus is, as a pane sees it.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum ThemeState {
    /// A pane the focus is not on.
    #[default]
    Unfocused,
    /// The pane the focus is on.
    Focused,
    /// The focused pane, with the user inside it.
    Entered,
}

/// The theme of a widget, and where the focus is for it.
#[derive(Clone, Default, Debug)]
pub struct ThemeWrapper {
    inner: Theme,
    state: ThemeState,
}

impl ThemeWrapper {
    pub fn new(theme: Theme) -> Self {
        Self {
            inner: theme,
            state: ThemeState::default(),
        }
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.inner = theme;
    }

    pub fn set_state(&mut self, state: ThemeState) {
        self.state = state;
    }

    /// Whether the user is inside the pane.
    pub fn entered(&self) -> bool {
        self.state == ThemeState::Entered
    }

    pub fn border(&self) -> Style {
        self.inner.border(self.state)
    }

    pub fn title(&self) -> Style {
        self.inner.title(self.state)
    }

    pub fn inner(&self) -> Theme {
        self.inner
    }

    pub fn base(&self) -> Style {
        self.inner.base()
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[test]
    fn the_themes_step_in_a_circle_through_every_one() {
        let count = ThemeSelection::iter().count();
        let mut theme = ThemeSelection::default();
        let mut seen = vec![theme.clone()];
        for _ in 1..count {
            theme = theme.next();
            assert!(!seen.contains(&theme), "{theme} comes twice");
            assert_eq!(theme.previous(), seen[seen.len() - 1]);
            seen.push(theme.clone());
        }
        assert_eq!(theme.next(), ThemeSelection::default());
        assert_eq!(ThemeSelection::default().previous(), theme);
    }

    #[test]
    fn the_ground_behind_the_cursor_is_not_the_background() {
        for selection in ThemeSelection::iter() {
            let theme = selection.theme();
            assert_ne!(theme.cursor_bg, theme.bg, "{selection}");
        }
    }

    #[test]
    fn a_theme_is_read_by_the_name_it_is_written_with() {
        for theme in ThemeSelection::iter() {
            assert_eq!(ThemeSelection::from_str(&theme.to_string()), Ok(theme));
        }
    }

    #[test]
    fn the_misspelt_name_of_a_theme_is_still_read() {
        let saved = ThemeSelection::from_str("Catpuccin Frappe");
        assert_eq!(saved, Ok(ThemeSelection::CatppuccinFrappe));
        assert_eq!(
            ThemeSelection::CatppuccinFrappe.to_string(),
            "Catppuccin Frappe"
        );
    }

    #[test]
    fn every_tone_is_told_from_plain_text_in_every_theme() {
        let tones = [
            Tone::Muted,
            Tone::Accent,
            Tone::Good,
            Tone::Warning,
            Tone::Error,
        ];
        for selection in ThemeSelection::iter() {
            let theme = selection.theme();
            for tone in tones {
                assert_ne!(theme.tone(tone), theme.base(), "{tone:?} in {selection}");
            }
        }
    }
}
