//! What an Android app has to hand over before it starts niketsu: its
//! context. The name servers are Android's to say, and it says them to a
//! context alone (hickory, under libp2p's DNS). FFmpeg, under mpv, opens the
//! files of other apps with it. And the surfaces that mpv draws into.

use std::sync::OnceLock;

use anyhow::{Result, ensure};
use jni::EnvUnowned;
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JObject};
use jni::sys::{jlong, jobject};
use tracing::warn;

static ATTACHED: OnceLock<()> = OnceLock::new();

/// Whether niketsu can start.
pub(crate) fn ensure_attached() -> Result<()> {
    ensure!(
        ATTACHED.get().is_some(),
        "AndroidContext.attach was not called"
    );
    Ok(())
}

/// `AndroidContext.attach` of `kotlin/android/AndroidContext.kt`. The first
/// context holds for the process: it is the application's.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_autumnal_niketsu_AndroidContext_attach<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    context: JObject<'local>,
) {
    let attach = env.with_env(|env| -> jni::errors::Result<()> {
        let vm = env.get_java_vm()?;
        let context = env.new_global_ref(context)?;
        ATTACHED.get_or_init(|| {
            crate::logcat::start();
            let (vm, context) = (vm.get_raw().cast(), context.into_raw().cast());
            // SAFETY: the one VM of the process, and a reference to the
            // context that is never let go of
            unsafe {
                ndk_context::initialize_android_context(vm, context);
                niketsu_mpv::android::attach(vm, context)
            }
            .map_err(|error| warn!(%error, "mpv plays no files of other apps"))
            .ok();
        });
        Ok(())
    });
    attach.resolve::<ThrowRuntimeExAndDefault>()
}

/// `SurfaceReference.hold` of `kotlin/android/SurfaceScreen.kt`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_autumnal_niketsu_SurfaceReference_hold<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
) -> jlong {
    let hold = env.with_env(|env| -> jni::errors::Result<jlong> {
        Ok(env.new_global_ref(surface)?.into_raw() as jlong)
    });
    hold.resolve::<ThrowRuntimeExAndDefault>()
}

/// `SurfaceReference.release`, with what `hold` gave.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_autumnal_niketsu_SurfaceReference_release<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    reference: jlong,
) {
    let release = env.with_env(|env| -> jni::errors::Result<()> {
        // SAFETY: `SurfaceScreen` gives back each reference of `hold` once
        drop(unsafe { env.global_from_raw::<JObject>(reference as jobject) });
        Ok(())
    });
    release.resolve::<ThrowRuntimeExAndDefault>()
}
