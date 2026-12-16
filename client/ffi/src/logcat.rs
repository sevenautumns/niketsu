//! niketsu's log in Android's, under the tag `niketsu`: `adb logcat -s
//! niketsu`. Android throws away what a program writes to its terminal.

use std::ffi::{CStr, CString, c_char, c_int};
use std::io::{self, Write};

use tracing::{Level, Metadata};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

const TAG: &CStr = c"niketsu";

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

/// Logs from now on, and the panics as well. Once for the process.
pub(crate) fn start() {
    let lines = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        // logcat says both itself
        .with_level(false)
        .without_time()
        .with_writer(Logcat)
        .with_filter(Targets::new().with_target("niketsu", Level::DEBUG));
    tracing_subscriber::registry().with(lines).try_init().ok();
    std::panic::set_hook(Box::new(|panic| write(Level::ERROR, &panic.to_string())));
}

fn write(level: Level, text: &str) {
    // the priorities of android/log.h
    let priority = match level {
        Level::TRACE => 2,
        Level::DEBUG => 3,
        Level::INFO => 4,
        Level::WARN => 5,
        Level::ERROR => 6,
    };
    let Ok(text) = CString::new(text.trim_end().replace('\0', "")) else {
        return;
    };
    // SAFETY: both are strings that outlive the call
    unsafe { __android_log_write(priority, TAG.as_ptr(), text.as_ptr()) };
}

struct Logcat;

impl<'a> MakeWriter<'a> for Logcat {
    type Writer = Line;

    fn make_writer(&'a self) -> Line {
        Line(Level::INFO, Vec::new())
    }

    fn make_writer_for(&'a self, event: &Metadata<'_>) -> Line {
        Line(*event.level(), Vec::new())
    }
}

/// What is logged at once, which logcat takes as one line.
struct Line(Level, Vec<u8>);

impl Write for Line {
    fn write(&mut self, part: &[u8]) -> io::Result<usize> {
        self.1.write(part)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        write(self.0, &String::from_utf8_lossy(&self.1));
    }
}
