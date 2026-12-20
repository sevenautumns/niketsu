//! How the iced front end looks, decided once: the tokens of
//! `client/ui/DESIGN.md` §7, the colour of a [`Tone`], the three roles of a
//! button and the frames. A view takes all of these from here and names no
//! size and no colour of its own; clippy holds it to that (`clippy.toml`).

use std::sync::LazyLock;

use iced::theme::palette::{Pair, Palette, darken, is_dark, lighten, mix};
use iced::widget::{button, container, pick_list, progress_bar, text, toggler};
use iced::{Background, Border, Color, Font, Theme, border, font};
use niketsu_core::ui::{self, Tone};

/// The space between things and around them.
pub mod space {
    /// Between the rows of a list, and around the text of a row.
    pub const XS: f32 = 2.0;
    /// Between the controls of a row, between panes, inside a pane.
    pub const S: f32 = 5.0;
    /// Between the rows of a form, and inside a modal.
    pub const M: f32 = 10.0;
    /// Between the sections of a form, and around a modal.
    pub const L: f32 = 20.0;
}

/// The sizes of text.
pub mod text_size {
    pub const BODY: f32 = 14.0;
    /// The title of a pane, the heading of a section.
    pub const HEADING: f32 = 18.0;
    /// The title of a modal.
    pub const TITLE: f32 = 24.0;
}

/// The widths that are not left to the content.
pub mod width {
    /// The labels of a form.
    pub const LABEL: f32 = 150.0;
    /// The menu of a playlist video.
    pub const MENU: f32 = 250.0;
    /// A modal with a form in it, at most.
    pub const FORM: f32 = 600.0;
}

/// The width of a frame, and of a line drawn as a mark.
pub const BORDER: f32 = 1.0;
/// How round a corner is.
pub const RADIUS: f32 = 5.0;

/// The font of what stands out by weight: the user's own name in the chat.
pub const BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..Font::DEFAULT
};

/// How much of the text colour is left of text that is context, not
/// content.
const MUTED: f32 = 0.6;

/// How much brighter plain text is than its ground, or darker, before it
/// counts as read with ease: the contrast WCAG asks of body text.
const LEGIBLE: f32 = 4.5;
/// The same for text in a colour of the theme, a tone that is not plain:
/// the contrast WCAG asks of large text and of the parts of an interface.
/// Its colour says as much as its words, and a theme keeps its own colour
/// wherever it reads that well.
const LEGIBLE_HUE: f32 = 3.0;
/// How far a colour is moved from the ground at a time to get there, and
/// how often at most.
const STEP: f32 = 0.05;
const STEPS: usize = 10;

/// A colour of the theme as the colour of text on `ground`, read with the
/// contrast `least`. A theme picks its colours for the ground of a button,
/// and some are too close to a ground to be read on it: those are moved
/// away from it, and keep their hue as far as they can.
fn legible(ground: Color, colour: Color, least: f32) -> Color {
    let reads = |colour: Color| colour.relative_contrast(ground) >= least;
    let away = match is_dark(ground) {
        true => lighten,
        false => darken,
    };
    let mut moved = colour;
    for _ in 0..STEPS {
        if reads(moved) {
            return moved;
        }
        moved = away(moved, STEP);
    }
    if reads(moved) {
        return moved;
    }
    // Moved that way, a colour of much chroma leaves what a screen can
    // show before it reads: mixed with the end of the scale away from the
    // ground instead, a step at a time, it keeps what of its hue it can.
    let end = match Color::WHITE.relative_contrast(ground) >= Color::BLACK.relative_contrast(ground)
    {
        true => Color::WHITE,
        false => Color::BLACK,
    };
    (1..=STEPS)
        .map(|step| mix(colour, end, step as f32 / STEPS as f32))
        .find(|mixed| reads(*mixed))
        .unwrap_or(end)
}

/// Core's themes as iced draws with them, in core's order.
static THEMES: LazyLock<Vec<Theme>> = LazyLock::new(|| ui::Theme::ALL.iter().map(theme).collect());

/// Every theme the window offers.
pub fn themes() -> &'static [Theme] {
    &THEMES
}

/// The theme of this name, or the one the window starts with.
pub fn theme_named(name: &str) -> Theme {
    theme(&ui::Theme::named(name).unwrap_or(ui::Theme::DARK))
}

/// A theme of core's, whose name is what it is written down by.
fn theme(theme: &ui::Theme) -> Theme {
    let colour = |rgb: u32| {
        let [_, red, green, blue] = rgb.to_be_bytes();
        Color::from_rgb8(red, green, blue)
    };
    let palette = Palette {
        background: colour(theme.background),
        text: colour(theme.text),
        primary: colour(theme.accent),
        success: colour(theme.good),
        warning: colour(theme.warning),
        danger: colour(theme.error),
    };
    Theme::custom(theme.name, palette)
}

/// The window's own ground, and its text.
fn window(theme: &Theme) -> Pair {
    let palette = theme.palette();
    Pair {
        color: palette.background,
        text: palette.text,
    }
}

/// What a row of a list stands on, and its text: a picked row on the
/// accent's weak ground, as where the user is; any other on the window's.
fn row(theme: &Theme, picked: bool) -> Pair {
    match picked {
        true => {
            let ground = theme.extended_palette().primary.weak;
            Pair {
                text: legible(ground.color, ground.text, LEGIBLE),
                ..ground
            }
        }
        false => window(theme),
    }
}

/// The ground of a row of a list, picked or not, while the pointer is not
/// over it: what is drawn over a row's end ends in it.
pub fn row_ground(theme: &Theme, picked: bool) -> Color {
    row(theme, picked).color
}

/// What a row of a list that is not picked stands on while the pointer
/// is over it: the theme's faintest ground, and its text.
fn pointed(theme: &Theme) -> Pair {
    theme.extended_palette().background.weak
}

/// The ground of a row of a list that is not picked, while the pointer is
/// over it: it can be clicked.
pub fn pointed_ground(theme: &Theme) -> Color {
    pointed(theme).color
}

/// The one mapping of a tone to the colours of a theme, for text that
/// stands on `ground`. Plain text has none of its own: it takes the colour
/// of where it stands.
fn colour(theme: &Theme, tone: Tone, ground: Pair) -> Option<Color> {
    let palette = theme.palette();
    let of_theme = |colour| Some(legible(ground.color, colour, LEGIBLE_HUE));
    match tone {
        Tone::Normal => None,
        Tone::Muted => Some(ground.text.scale_alpha(MUTED)),
        Tone::Accent => of_theme(palette.primary),
        Tone::Good => of_theme(palette.success),
        Tone::Warning => of_theme(palette.warning),
        Tone::Error => of_theme(palette.danger),
    }
}

/// The style of text in `tone`.
pub fn tone(tone: Tone) -> impl Fn(&Theme) -> text::Style {
    move |theme| text::Style {
        color: colour(theme, tone, window(theme)),
    }
}

/// The style of text in `tone` on a row of a list, picked or not: it
/// reads on the row's ground, and on a row that is not picked also while
/// the pointer is over it.
pub fn row_tone(tone: Tone, picked: bool) -> impl Fn(&Theme) -> text::Style {
    move |theme| {
        let ground = match picked {
            true => row(theme, picked),
            false => pointed(theme),
        };
        text::Style {
            color: colour(theme, tone, ground),
        }
    }
}

/// The main action of a view. A view has at most one.
pub fn primary(theme: &Theme, status: button::Status) -> button::Style {
    rounded(button::primary(theme, status))
}

/// Any action that is neither the main one nor a removal.
pub fn plain(theme: &Theme, status: button::Status) -> button::Style {
    rounded(button::secondary(theme, status))
}

/// A removal, and nothing else.
pub fn destructive(theme: &Theme, status: button::Status) -> button::Style {
    rounded(button::danger(theme, status))
}

/// A list to pick an action from, closed: it looks like the plain button
/// it is, and says what it holds where a list shows what is picked.
pub fn action_list(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let hovered = match status {
        pick_list::Status::Active => button::Status::Active,
        pick_list::Status::Hovered | pick_list::Status::Opened { .. } => button::Status::Hovered,
    };
    let button = plain(theme, hovered);
    let background = button
        .background
        .unwrap_or(Background::Color(theme.palette().background));
    pick_list::Style {
        text_color: button.text_color,
        placeholder_color: button.text_color,
        handle_color: button.text_color,
        background,
        border: button.border,
    }
}

fn rounded(style: button::Style) -> button::Style {
    button::Style {
        border: border::rounded(RADIUS),
        ..style
    }
}

/// A row of a list that can be picked: a playlist video, a result of a
/// search. The picked one stands on the accent's ground, where the user
/// is, and its text keeps its tones ([`row_tone`]); another stands on the
/// faintest ground of the theme while the pointer is over it, as one that
/// can be clicked.
pub fn list_row(picked: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (background, text_color) = match (picked, over) {
            (false, true) => (Some(pointed_ground(theme)), pointed(theme).text),
            (false, false) => (None, row(theme, picked).text),
            (true, _) => (Some(row_ground(theme, picked)), row(theme, picked).text),
        };
        button::Style {
            background: background.map(Background::Color),
            text_color,
            border: border::rounded(RADIUS),
            ..button::Style::default()
        }
    }
}

fn frame(theme: &Theme) -> Border {
    Border {
        color: theme.extended_palette().background.strong.color,
        width: BORDER,
        radius: RADIUS.into(),
    }
}

/// The band behind the heading of a pane: the theme's faintest ground.
pub fn heading(theme: &Theme) -> container::Style {
    let band = theme.extended_palette().background.weak;
    container::Style {
        background: Some(Background::Color(band.color)),
        text_color: Some(band.text),
        border: border::rounded(RADIUS),
        ..container::Style::default()
    }
}

/// The frame of a pane of the main window.
pub fn pane(theme: &Theme) -> container::Style {
    container::Style {
        border: frame(theme),
        ..container::Style::default()
    }
}

/// How much of the window is hidden behind a modal: the strength of the
/// layer of the window's ground laid over it.
const DIM: f32 = 0.5;

/// What lies on the window, a modal: the theme's faintest ground, and its
/// text.
fn surface(theme: &Theme) -> Pair {
    theme.extended_palette().background.weak
}

/// The style of text in `tone` in a modal, or on the band of a pane's
/// heading: it reads on their ground, the theme's faintest.
pub fn modal_tone(tone: Tone) -> impl Fn(&Theme) -> text::Style {
    move |theme| text::Style {
        color: colour(theme, tone, surface(theme)),
    }
}

/// The surface of a modal: framed like a pane, on a ground of its own,
/// and nothing of the window below shows through.
pub fn modal(theme: &Theme) -> container::Style {
    let surface = surface(theme);
    container::Style {
        background: Some(Background::Color(surface.color)),
        text_color: Some(surface.text),
        ..pane(theme)
    }
}

/// What lies between a modal and the window: the window's ground at the
/// strength of [`DIM`], so that what lies on top is plain.
pub fn backdrop(theme: &Theme) -> container::Style {
    let window = theme.palette().background.scale_alpha(DIM);
    container::Style {
        background: Some(Background::Color(window)),
        ..container::Style::default()
    }
}

/// How far the scan of the library is.
pub fn progress(theme: &Theme) -> progress_bar::Style {
    progress_bar::Style {
        border: border::rounded(RADIUS),
        ..progress_bar::primary(theme)
    }
}

/// The colour of the line that shows where a dragged video lands: the
/// accent's, held as its tone is.
pub fn insert_hint(theme: &Theme) -> Color {
    legible(
        theme.palette().background,
        theme.palette().primary,
        LEGIBLE_HUE,
    )
}

/// How much of the knob of a switch that is on shows while the pointer is
/// over it, as iced has it.
const KNOB_POINTED: f32 = 0.5;

/// The switch "Ready": on, it is `Good`, as "Ready" is in the users; off,
/// it is as any other switch, whose on is the accent's.
pub fn ready(theme: &Theme, status: toggler::Status) -> toggler::Style {
    let style = toggler::default(theme, status);
    let good = theme.extended_palette().success.base;
    let knob = match status {
        toggler::Status::Active { is_toggled: true } => good.text,
        toggler::Status::Hovered { is_toggled: true } => good.text.scale_alpha(KNOB_POINTED),
        _ => return style,
    };
    toggler::Style {
        background: Background::Color(good.color),
        foreground: Background::Color(knob),
        ..style
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tones a theme gives a colour of its own: they are moved until
    /// they read.
    const HUES: [Tone; 4] = [Tone::Accent, Tone::Good, Tone::Warning, Tone::Error];

    /// What `Muted` is held to: it is the theme's text, fainter on purpose,
    /// and no more than that text can give. The faintest of [`themes`]
    /// is Solarized Light's on its window, 2.2.
    const FAINT: f32 = 2.0;

    /// The contrast text in `tone` is held to.
    fn least(tone: Tone) -> f32 {
        match tone {
            Tone::Normal => LEGIBLE,
            Tone::Muted => FAINT,
            Tone::Accent | Tone::Good | Tone::Warning | Tone::Error => LEGIBLE_HUE,
        }
    }

    /// `colour` as it shows on `ground`: what shows through it mixed in.
    fn on(colour: Color, ground: Color) -> Color {
        let a = colour.a;
        Color::from_rgb(
            colour.r * a + ground.r * (1.0 - a),
            colour.g * a + ground.g * (1.0 - a),
            colour.b * a + ground.b * (1.0 - a),
        )
    }

    /// How well text in `tone`, as mapped for `ground`, reads on `on`.
    fn contrast(theme: &Theme, tone: Tone, ground: Pair, on: Color) -> f32 {
        let colour = colour(theme, tone, ground).unwrap_or(ground.text);
        self::on(colour, on).relative_contrast(on)
    }

    /// Every theme whose text in `tone`, as mapped for the ground `of`
    /// gives it, reads worse than the tone is held to on that ground or on
    /// the one `also` gives, with how well it reads there.
    fn unread(
        tone: Tone,
        of: impl Fn(&Theme) -> Pair,
        also: impl Fn(&Theme) -> Color,
    ) -> Vec<(String, f32)> {
        let worst = |theme: &Theme| {
            let ground = of(theme);
            let on = |colour| contrast(theme, tone, ground, colour);
            on(ground.color).min(on(also(theme)))
        };
        themes()
            .iter()
            .map(|theme| (theme.to_string(), worst(theme)))
            .filter(|(_, contrast)| *contrast < least(tone))
            .collect()
    }

    /// The ground a pair gives, alone.
    fn itself(of: fn(&Theme) -> Pair) -> impl Fn(&Theme) -> Color {
        move |theme| of(theme).color
    }

    #[test]
    fn every_tone_of_every_theme_reads_on_the_window() {
        for tone in HUES.into_iter().chain([Tone::Muted]) {
            assert_eq!(unread(tone, window, itself(window)), vec![], "{tone:?}");
        }
    }

    #[test]
    fn every_tone_of_every_theme_reads_on_a_picked_row() {
        let picked = |theme: &Theme| row(theme, true);
        let alone = |theme: &Theme| row_ground(theme, true);
        for tone in HUES.into_iter().chain([Tone::Normal, Tone::Muted]) {
            assert_eq!(unread(tone, picked, alone), vec![], "{tone:?}");
        }
    }

    #[test]
    fn every_tone_of_every_theme_reads_on_a_row_under_the_pointer_and_off_it() {
        let window = |theme: &Theme| theme.palette().background;
        for tone in HUES.into_iter().chain([Tone::Muted]) {
            assert_eq!(unread(tone, pointed, window), vec![], "{tone:?}");
        }
    }

    #[test]
    fn a_row_that_is_not_picked_stands_on_the_window() {
        for theme in themes() {
            let style = list_row(false)(theme, button::Status::Active);
            assert_eq!(style.background, None, "{theme}");
            assert_eq!(row_ground(theme, false), theme.palette().background);
        }
    }

    #[test]
    fn a_row_under_the_pointer_stands_on_a_ground_of_its_own_unless_picked() {
        for theme in themes() {
            let pointed = |picked| list_row(picked)(theme, button::Status::Hovered).background;
            let ground = |colour| Some(Background::Color(colour));
            assert_eq!(pointed(false), ground(pointed_ground(theme)), "{theme}");
            assert_eq!(pointed(true), ground(row_ground(theme, true)), "{theme}");
        }
    }

    #[test]
    fn a_colour_that_reads_already_stays_as_the_theme_has_it() {
        let theme = theme_named("Light");
        let ground = theme.palette().background;
        assert_eq!(legible(ground, Color::BLACK, LEGIBLE), Color::BLACK);
    }

    #[test]
    fn a_tone_that_reads_at_three_to_one_keeps_the_colour_of_the_theme() {
        let theme = theme_named("Dark");
        let picked = row(&theme, true);
        let warning = theme.palette().warning;
        assert!(warning.relative_contrast(picked.color) < LEGIBLE);
        assert_eq!(colour(&theme, Tone::Warning, picked), Some(warning));
    }

    #[test]
    fn every_tone_of_every_theme_reads_on_a_modal() {
        for tone in HUES.into_iter().chain([Tone::Normal, Tone::Muted]) {
            assert_eq!(unread(tone, surface, itself(surface)), vec![], "{tone:?}");
        }
    }

    #[test]
    fn a_colour_too_close_to_its_ground_is_moved_until_it_reads() {
        for theme in themes() {
            let ground = theme.palette().background;
            for least in [LEGIBLE, LEGIBLE_HUE] {
                let moved = legible(ground, ground, least);
                assert!(moved.relative_contrast(ground) >= least, "{theme}");
            }
        }
    }

    #[test]
    fn ready_on_is_good_and_off_as_any_switch() {
        let on = toggler::Status::Active { is_toggled: true };
        let off = toggler::Status::Active { is_toggled: false };
        for theme in themes() {
            let good = theme.extended_palette().success.base.color;
            assert_eq!(
                ready(theme, on).background,
                Background::Color(good),
                "{theme}"
            );
            assert_eq!(ready(theme, off), toggler::default(theme, off), "{theme}");
        }
    }
}
