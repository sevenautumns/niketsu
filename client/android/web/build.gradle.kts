// The page: the screens in a browser, on niketsu's own WebAssembly
// (`client/ffi` for wasm32). `gradle -p client/android :web:page` builds it
// into build/page, and `:web:zip` packs that as niketsu-web.zip. In the shell
// `nix develop .#web`, which has Binaryen, the toolchain for wasm32 and the
// fonts.
@file:OptIn(ExperimentalWasmDsl::class)

import org.jetbrains.kotlin.gradle.ExperimentalWasmDsl

plugins {
    kotlin("multiplatform")
    kotlin("plugin.compose")
    id("org.jetbrains.compose")
}

kotlin {
    wasmJs {
        outputModuleName = "screens"
        browser()
        binaries.executable()
        // a page for a test that draws nothing: check.mjs asks through the Kotlin the screens ask through
        val main = compilations.getByName("main")
        val probe = compilations.create("probe") { associateWith(main) }
        binaries.executable(probe)
    }
    sourceSets.wasmJsMain.dependencies {
        implementation(project(":ui"))
        // what Esc and the browser's Back are handed to
        implementation("org.jetbrains.compose.ui:ui-backhandler:1.9.3")
    }
}

// niketsu's own WebAssembly, built for size. Cargo knows what is up to date,
// so it is always asked. The flake's package builds it itself, and names where
// it is.
val rust: Any = System.getenv("NIKETSU_WEB_RUST")?.let(::File) ?: tasks.register<Exec>("rust") {
    val out = layout.buildDirectory.dir("rust")
    outputs.dir(out)
    outputs.upToDateWhen { false }
    commandLine("bash", "$projectDir/rust.sh", out.get().asFile.path)
}

val page = tasks.register<Sync>("page") {
    into(layout.buildDirectory.dir("page"))
    // what comes from Nix's store cannot be written, and the next build could
    // not put another in its place
    filePermissions { unix("rw-r--r--") }
    from(rust)
    from(tasks.named("wasmJsProductionExecutableCompileSync")) {
        include("screens.uninstantiated.mjs", "screens.wasm", "skiko.mjs", "skiko.wasm")
    }
    from("index.html")
    // Japanese, emoji and a bold face, which the page fetches as
    // `fonts/ipaexg.ttf`, `fonts/emoji.ttf` and `fonts/roboto-bold.ttf`: the
    // shell names where they are, each beside its licence. Without them the
    // page draws with the one face Compose brings.
    System.getenv("NIKETSU_FONTS")?.let { fonts ->
        from(fonts) { into("fonts") }
    }
}

// The probe that check.mjs asks where a browser draws nothing: never shipped.
tasks.register<Sync>("probe") {
    into(layout.buildDirectory.dir("probe"))
    from(rust)
    from(tasks.named("wasmJsProbeProbeProductionExecutableCompileSync")) {
        include("screens-probe.uninstantiated.mjs", "screens-probe.wasm", "skiko.mjs", "skiko.wasm")
    }
    from("probe.html") { rename { "index.html" } }
}

tasks.register<Zip>("zip") {
    archiveFileName = "niketsu-web.zip"
    destinationDirectory = layout.buildDirectory
    from(page)
}
