// The screens. They know nothing of Android or of the bindings: iOS is to
// have them as well, and the tests draw them on the JVM.
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    kotlin("multiplatform")
    kotlin("plugin.compose")
    id("org.jetbrains.compose")
    id("com.android.library")
}

kotlin {
    androidTarget { compilerOptions { jvmTarget = JvmTarget.JVM_17 } }
    jvm { compilerOptions { jvmTarget = JvmTarget.JVM_17 } }

    sourceSets {
        commonMain.dependencies {
            api(compose.foundation)
            api(compose.material3)
            implementation(compose.ui)
            implementation("org.jetbrains.compose.ui:ui-backhandler:1.9.3")
        }
        jvmTest.dependencies {
            implementation(kotlin("test"))
            implementation(compose.desktop.currentOs)
            implementation(compose.desktop.uiTestJUnit4)
        }
    }
}

android {
    namespace = "de.autumnal.niketsu.ui"
    compileSdk = rootProject.extra["platform"] as Int
    buildToolsVersion = rootProject.extra["buildTools"] as String
    defaultConfig { minSdk = 28 }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
