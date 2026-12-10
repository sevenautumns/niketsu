//! How the iced front end looks, decided once: the tokens of
//! `client/ui/DESIGN.md` §7, the colour of a [`Tone`], the three roles of a
//! button and the frames. A view takes all of these from here and names no
//! size and no colour of its own; clippy holds it to that (`clippy.toml`).

use iced::gradient::Linear;
use iced::theme::palette::{darken, is_dark, lighten};
use iced::widget::{button, container, pick_list, progress_bar, text};
use iced::{Background, Border, Color, Degrees, Font, Theme, border, font};
use niketsu_core::ui::Tone;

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

/// How much brighter text is than its ground, or darker, before it counts
/// as read with ease: the contrast WCAG asks of body text.
const LEGIBLE: f32 = 4.5;
/// How far a colour is moved from the ground at a time to get there, and
/// how often at most.
const STEP: f32 = 0.05;
const STEPS: usize = 10;

/// A colour of the theme as the colour of text. A theme picks its colours
/// for the ground of a button, and some are too close to its background to
/// be read on it: those are moved away from it, and keep their hue.
fn legible(theme: &Theme, colour: Color) -> Color {
    let ground = theme.palette().background;
    let away = match is_dark(ground) {
        true => lighten,
        false => darken,
    };
    let mut colour = colour;
    for _ in 0..STEPS {
        if colour.relative_contrast(ground) >= LEGIBLE {
            break;
        }
        colour = away(colour, STEP);
    }
    colour
}

/// The one mapping of a tone to the colours of a theme. Plain text has
/// none of its own: it takes the colour of where it stands.
fn colour(theme: &Theme, tone: Tone) -> Option<Color> {
    let palette = theme.palette();
    let of_theme = |colour| Some(legible(theme, colour));
    match tone {
        Tone::Normal => None,
        Tone::Muted => Some(palette.text.scale_alpha(MUTED)),
        Tone::Accent => of_theme(palette.primary),
        Tone::Good => of_theme(palette.success),
        Tone::Warning => of_theme(palette.warning),
        Tone::Error => of_theme(palette.danger),
    }
}

/// The style of text in `tone`.
pub fn tone(tone: Tone) -> impl Fn(&Theme) -> text::Style {
    move |theme| text::Style {
        color: colour(theme, tone),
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
/// search. The picked one stands on a ground of its own; its text keeps
/// its tones.
pub fn list_row(picked: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, _status| {
        let ground = theme.extended_palette().background.strong;
        let (background, text_color) = match picked {
            true => (Some(Background::Color(ground.color)), ground.text),
            false => (None, theme.palette().text),
        };
        button::Style {
            background,
            text_color,
            border: border::rounded(RADIUS),
            ..button::Style::default()
        }
    }
}

/// What lies over the right end of a name on a row of a list: the ground
/// of the row, from clear, so that a name clipped there fades out.
pub fn fade(picked: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let ground = match picked {
            true => theme.extended_palette().background.strong.color,
            false => theme.palette().background,
        };
        let clear = Color { a: 0.0, ..ground };
        let rightwards = Linear::new(Degrees(90.0));
        container::Style {
            background: Some(rightwards.add_stop(0.0, clear).add_stop(1.0, ground).into()),
            ..container::Style::default()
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

/// The frame of a pane of the main window.
pub fn pane(theme: &Theme) -> container::Style {
    container::Style {
        border: frame(theme),
        ..container::Style::default()
    }
}

/// The surface of a modal: framed like a pane, and nothing of the window
/// below shows through.
pub fn modal(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(theme.palette().background)),
        ..pane(theme)
    }
}

/// How far the scan of the library is.
pub fn progress(theme: &Theme) -> progress_bar::Style {
    progress_bar::Style {
        border: border::rounded(RADIUS),
        ..progress_bar::primary(theme)
    }
}

/// The colour of the line that shows where a dragged video lands.
pub fn insert_hint(theme: &Theme) -> Color {
    legible(theme, theme.palette().primary)
}
