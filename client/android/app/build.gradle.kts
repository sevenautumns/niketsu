import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    kotlin("android")
    kotlin("plugin.compose")
}

// A phone is arm64, and the emulator x86_64. `-Pabis=x86_64` builds for one.
val abis = (findProperty("abis") as String? ?: "arm64-v8a,x86_64").split(",")
val kotlinOfTheBindings = rootDir.resolve("../ffi/kotlin")

// niketsu has one version, the workspace's
val version = Regex("""(?m)^version = "(\d+)\.(\d+)\.(\d+)"""")
    .find(rootDir.resolve("../../Cargo.toml").readText())!!
    .destructured.toList()

// `-Pnightly=$(git log -1 --format=%ct)` builds the nightly of that commit: an
// app of its own, which stands beside the release on a phone, and of two
// nightlies the one of the later commit is the update.
val nightly: Instant? = (findProperty("nightly") as String?)?.let { Instant.ofEpochSecond(it.toLong()) }

// What a release is signed with. Without it the APK is unsigned, and no phone
// takes it. An update has to be signed with the same key.
val keystore: String? = System.getenv("NIKETSU_KEYSTORE")

android {
    namespace = "de.autumnal.niketsu.app"
    compileSdk = rootProject.extra["platform"] as Int
    buildToolsVersion = rootProject.extra["buildTools"] as String
    // what takes the symbols out of the libraries
    val ndk = File(System.getenv("ANDROID_NDK_HOME")).canonicalFile
    ndkPath = ndk.path
    ndkVersion = ndk.name
    defaultConfig {
        applicationId = "de.autumnal.niketsu"
        // the Kotlin of the bindings calls `reachabilityFence`, which came with 28
        minSdk = 28
        targetSdk = compileSdk
        versionCode = version.fold(0) { code, part -> code * 1000 + part.toInt() }
        versionName = version.joinToString(".")
        if (nightly != null) {
            applicationIdSuffix = ".nightly"
            // in minutes, as it has to stay below 2 100 000 000
            versionCode = (nightly.epochSecond / 60).toInt()
            versionNameSuffix = DateTimeFormatter.ofPattern("'-nightly.'yyyyMMdd.HHmm").withZone(ZoneOffset.UTC).format(nightly)
        }
        ndk { abiFilters += abis }
    }
    sourceSets["main"].apply {
        kotlin.srcDirs(kotlinOfTheBindings.resolve("src"), kotlinOfTheBindings.resolve("android"))
    }
    signingConfigs {
        if (keystore != null) create("release") {
            storeFile = File(keystore)
            storePassword = System.getenv("NIKETSU_KEYSTORE_PASSWORD")
            keyAlias = "niketsu"
            keyPassword = storePassword
        }
    }
    buildTypes {
        // nothing is shrunk: the bindings and JNA are found by their names
        release { signingConfig = signingConfigs.findByName("release") }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin { compilerOptions { jvmTarget = JvmTarget.JVM_17 } }

dependencies {
    implementation(project(":ui"))
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.9.4")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    // what the Kotlin of the bindings calls the library with
    implementation("net.java.dev.jna:jna:5.19.1@aar")
}

// The library and mpv's, and the Kotlin of the bindings, for a debug build and
// for a release. Cargo knows what is up to date, so it is always asked.
for (type in listOf("debug", "release")) {
    val native = layout.buildDirectory.dir("native/$type")
    android.sourceSets[type].apply {
        kotlin.srcDir(native.map { it.dir("kotlin") })
        jniLibs.srcDir(native.map { it.dir("jni") })
        // the nightly's name, over the one in src/main
        if (nightly != null) res.srcDir("src/nightly/res")
    }
    val name = type.replaceFirstChar(Char::uppercase)
    val bindings = tasks.register<Exec>("bindings$name") {
        commandLine(listOf("bash", "$rootDir/native.sh", type, native.get().asFile.path) + abis)
        // the nightly's relay (client/core/src/config.rs)
        if (nightly != null) environment("NIKETSU_NIGHTLY", "1")
    }
    tasks.matching { it.name == "pre${name}Build" }.configureEach { dependsOn(bindings) }
}
