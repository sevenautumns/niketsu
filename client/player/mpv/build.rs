use std::path::PathBuf;

use anyhow::{Context, Result};
use bindgen::EnumVariation;
use bindgen::callbacks::{DeriveInfo, ParseCallbacks};

fn main() -> Result<()> {
    let outdir = std::env::var_os("OUT_DIR").context("No outdir found")?;

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap();
    let mut bindings = bindgen::Builder::default();
    if target_os == "android" {
        // libmpv is no part of Android, and neither are its headers
        bindings = bindings.clang_arg(format!("-I{}/include", mpv_source()));
        // cargo-ndk names the target without its API level, which the
        // headers of the NDK want; it makes no difference to mpv's
        bindings = bindings.clang_arg("-D__ANDROID_MIN_SDK_VERSION__=28");
    }
    let bindings = bindings
        .header_contents(
            "mpv.h",
            "#include <mpv/client.h>\n#include <mpv/stream_cb.h>",
        )
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))
        .parse_callbacks(Box::new(CustomCallback))
        .default_enum_style(EnumVariation::Rust {
            non_exhaustive: true,
        })
        .layout_tests(true)
        .generate()
        .context("Unable to generate bindings")?;
    bindings
        .write_to_file(PathBuf::from(&outdir).join("libmpv.rs"))
        .context("Error writing bindgen")?;

    match target_os.as_str() {
        "linux" => link_arg_linux(),
        "macos" => link_arg_darwin(),
        "windows" => link_arg_windows(),
        "android" => link_arg_android(),
        other => panic!("unsupported target_os: {other}"),
    }

    Ok(())
}

/// Where a libmpv lies that the system does not bring.
fn mpv_source() -> String {
    println!("cargo:rerun-if-env-changed=MPV_SOURCE");
    std::env::var("MPV_SOURCE").expect("env var `MPV_SOURCE` not set")
}

fn link_arg_windows() {
    println!("cargo:rustc-link-search={}", mpv_source());
    println!("cargo:rustc-link-lib=mpv");
}

/// FFmpeg as well: it is told of the Java VM directly.
fn link_arg_android() {
    let abi = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64-v8a",
        "x86_64" => "x86_64",
        other => panic!("no libmpv for an Android on {other}"),
    };
    println!("cargo:rustc-link-search={}/jni/{abi}", mpv_source());
    println!("cargo:rustc-link-lib=mpv");
    println!("cargo:rustc-link-lib=avcodec");
}

fn link_arg_darwin() {
    println!("cargo:rustc-link-lib=mpv");
}

fn link_arg_linux() {
    println!("cargo:rustc-link-lib=mpv");
    println!("cargo:rustc-link-lib=X11");
    println!("cargo:rustc-link-lib=Xcursor");
    println!("cargo:rustc-link-lib=Xrandr");
    println!("cargo:rustc-link-lib=Xi");
    println!("cargo:rustc-link-lib=vulkan");
    println!("cargo:rustc-link-lib=wayland-egl");
    println!("cargo:rustc-link-lib=wayland-client");
    println!("cargo:rustc-link-lib=wayland-server");
    println!("cargo:rustc-link-arg=-lm");
}

#[derive(Debug)]
struct CustomCallback;

impl ParseCallbacks for CustomCallback {
    fn add_derives(&self, info: &DeriveInfo<'_>) -> Vec<String> {
        if info.name.eq("mpv_error") {
            return vec!["FromPrimitive".into(), "Display".into(), "Error".into()];
        }
        vec![]
    }
}
