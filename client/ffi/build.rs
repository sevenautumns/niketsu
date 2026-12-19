//! `uniffi`: where the bindings are UniFFI's, for Kotlin and Swift. That is
//! everywhere but in a browser, where they are wasm-bindgen's.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(uniffi)");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        println!("cargo::rustc-cfg=uniffi");
    }
}
