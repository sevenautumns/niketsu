// niketsu for Android: `gradle assembleDebug` in the shell `nix develop
// .#android`, which sets every variable that is read here.
plugins {
    id("com.android.application") version "8.13.2" apply false
    id("com.android.library") version "8.13.2" apply false
    kotlin("android") version "2.2.21" apply false
    kotlin("multiplatform") version "2.2.21" apply false
    kotlin("plugin.compose") version "2.2.21" apply false
    id("org.jetbrains.compose") version "1.9.3" apply false
}

// the SDK is the shell's, which Gradle can add nothing to: what is in it is
// what is used
val sdk = File(System.getenv("ANDROID_HOME") ?: error("not in the shell .#android"))
extra["buildTools"] = sdk.resolve("build-tools").list()!!.max()
extra["platform"] = System.getenv("ANDROID_PLATFORM").toInt()
