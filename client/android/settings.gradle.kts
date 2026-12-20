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
// app, and the screens are built for the JVM and for a browser. That shell
// names the SDK's platform as well: a machine with an SDK of its own has
// ANDROID_HOME in every shell, and that one is not what the app is built with.
val sdk: String? = System.getenv("ANDROID_HOME").takeIf { System.getenv("ANDROID_PLATFORM") != null }
gradle.rootProject { extra["sdk"] = sdk }

include(":ui", ":web")
if (sdk != null) include(":app")
