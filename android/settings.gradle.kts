pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("com[.]android(.*)")
                includeGroupByRegex("androidx(.*)")
                includeGroupByRegex("com[.]google[.]testing[.]platform(.*)")
            }
        }
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google {
            content {
                includeGroupByRegex("com[.]android(.*)")
                includeGroupByRegex("androidx(.*)")
                includeGroupByRegex("com[.]google[.]testing[.]platform(.*)")
                // Only `:push` asks for these.
                includeGroupByRegex("com[.]google[.](firebase|android[.]gms|android[.]datatransport)")
            }
        }
        mavenCentral()
    }
}

rootProject.name = "Moonship"
include(":app", ":bridge", ":terminal")
// Google's push, only in a build that names a relay for alerts (`app/build.gradle.kts`).
if (!providers.gradleProperty("moonship.alerts.relay").orNull.isNullOrEmpty()) include(":push")
