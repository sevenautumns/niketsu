pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "niketsu"

// Google's SDK, which the shell .#android alone has. Without it there is no
// app, and the screens are built for the JVM and for a browser.
val sdk: String? = System.getenv("ANDROID_HOME")
gradle.rootProject { extra["sdk"] = sdk }

include(":ui", ":web")
if (sdk != null) include(":app")
