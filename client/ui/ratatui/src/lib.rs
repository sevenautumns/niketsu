// Colour has one meaning (`client/ui/DESIGN.md` §5): a widget styles
// through a tone of `Theme`. clippy.toml bans naming a colour, and only the
// theme may.
#![deny(clippy::disallowed_types, clippy::disallowed_methods)]

mod command;
mod config;
mod handler;
mod keymap;
mod mouse;
mod perform;
#[allow(clippy::disallowed_types, clippy::disallowed_methods)]
mod theme;
mod view;
mod widget;

pub use view::RatatuiView as RatatuiUI;
