// clippy.toml bans literal colours, the button styles that show a state, and
// a button made anywhere but widget/control.rs.
// Only `styling` names them: a view takes a tone or a role from there.
#![deny(clippy::disallowed_types, clippy::disallowed_methods)]

use iced::Executor;

mod config;
mod main_window;
mod message;
mod perform;
mod shortcuts;
#[allow(clippy::disallowed_types, clippy::disallowed_methods)]
mod styling;
#[cfg(test)]
mod tests;
mod view;
mod widget;

pub use self::view::View as IcedUI;

#[derive(Debug)]
pub struct PreExistingTokioRuntime;

impl Executor for PreExistingTokioRuntime {
    fn new() -> Result<Self, futures::io::Error>
    where
        Self: Sized,
    {
        Ok(Self)
    }

    #[allow(clippy::let_underscore_future)]
    fn spawn(&self, future: impl futures::Future<Output = ()> + Send + 'static) {
        let _ = tokio::task::spawn(future);
    }

    fn block_on<T>(&self, future: impl futures::Future<Output = T>) -> T {
        futures::executor::block_on(future)
    }
}
