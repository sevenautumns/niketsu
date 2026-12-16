import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    kotlin("android")
    kotlin("plugin.compose")
}

// A phone is arm64, and the emulator x86_64. `-Pabis=x86_64` builds for one.
val abis = (findProperty("abis") as String? ?: "arm64-v8a,x86_64").split(",")
val kotlinOfTheBindings = rootDir.resolve("../ffi/kotlin")
val native = layout.buildDirectory.dir("native")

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
        versionCode = 1
        versionName = "0.1.0"
        ndk { abiFilters += abis }
    }
    sourceSets["main"].apply {
        kotlin.srcDirs(kotlinOfTheBindings.resolve("src"), kotlinOfTheBindings.resolve("android"))
        kotlin.srcDir(native.map { it.dir("kotlin") })
        jniLibs.srcDir(native.map { it.dir("jni") })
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

// The library and mpv's, and the Kotlin of the bindings. Cargo knows what is
// up to date, so it is always asked.
val bindings by tasks.registering(Exec::class) {
    commandLine(listOf("bash", "$rootDir/native.sh", native.get().asFile.path) + abis)
}

tasks.named("preBuild") { dependsOn(bindings) }
