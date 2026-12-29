plugins {
    id("com.android.library")
}

// Google's push, and the only place that has any of Google's code. A build has this module only where it names a relay for alerts, see `app/build.gradle.kts`.
android {
    namespace = "com.bgnresearch.moonship.push"
    compileSdk = 37
    buildToolsVersion = "37.0.0"
    defaultConfig {
        minSdk = 26
        consumerProguardFiles("consumer-rules.pro")
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("com.google.firebase:firebase-messaging:26.0.3")
}
