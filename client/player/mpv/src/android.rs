//! What FFmpeg has to know of an Android before mpv uses it.

use std::ffi::{c_int, c_void};

use anyhow::{Result, ensure};

unsafe extern "C" {
    fn av_jni_set_java_vm(vm: *mut c_void, log: *mut c_void) -> c_int;
    fn av_jni_set_android_app_ctx(context: *mut c_void, log: *mut c_void) -> c_int;
}

/// Hands over the Java VM, for the decoders and the sound, and the context
/// of the app, for files named by a `content://`. Once, before the first
/// player.
///
/// # Safety
/// `vm` is the `JavaVM` of the process, and `context` a global reference to
/// an `android.content.Context` that is never let go of.
pub unsafe fn attach(vm: *mut c_void, context: *mut c_void) -> Result<()> {
    let log = std::ptr::null_mut();
    unsafe {
        ensure!(av_jni_set_java_vm(vm, log) == 0, "FFmpeg refused the VM");
        ensure!(
            av_jni_set_android_app_ctx(context, log) == 0,
            "FFmpeg refused the context"
        );
    }
    Ok(())
}
