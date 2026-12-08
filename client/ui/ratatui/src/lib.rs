// clippy.toml bans literal colours. They are still all over the views, so the
// bans are off: session 6 of client/ui/PLAN.md turns this into `deny` and
// allows them in `theme` alone.
#![allow(clippy::disallowed_types, clippy::disallowed_methods)]

mod config;
mod handler;
mod keymap;
mod perform;
mod theme;
mod view;
mod widget;

pub use view::RatatuiView as RatatuiUI;
