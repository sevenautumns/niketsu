//! What an Android app has to hand over before it starts niketsu: its
//! context. The name servers are Android's to say, and it says them to a
//! context alone (hickory, under libp2p's DNS).

use std::sync::OnceLock;

use anyhow::{Result, ensure};
use jni::EnvUnowned;
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JObject};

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
            // SAFETY: the one VM of the process, and a reference to the
            // context that is never let go of
            unsafe {
                ndk_context::initialize_android_context(
                    vm.get_raw().cast(),
                    context.into_raw().cast(),
                );
            }
        });
        Ok(())
    });
    attach.resolve::<ThrowRuntimeExAndDefault>()
}
