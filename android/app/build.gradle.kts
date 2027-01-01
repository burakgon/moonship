import java.util.zip.ZipFile

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val packageVersion = rootDir.resolve("../Cargo.toml").readLines()
    .dropWhile { it != "[workspace.metadata]" }.drop(1).takeWhile { !it.startsWith("[") }
    .single { it.startsWith("version = ") }.substringAfter('"').substringBefore('"')

// Alerts to a phone whose app is closed go by a relay and Google's push. Both are named here, by properties of the build (`-P…` or `~/.gradle/gradle.properties`), and are empty unless
// somebody fills them in: then nothing of Google's is in the package, and the app says nothing of such alerts.
fun setting(name: String) = providers.gradleProperty(name).orNull.orEmpty()
val alertsRelay = setting("moonship.alerts.relay")

android {
    namespace = "com.bgnresearch.moonship"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    buildToolsVersion = "37.0.0"
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "com.bgnresearch.moonship"
        minSdk = 26
        targetSdk = 37
        versionCode = 70
        versionName = packageVersion
        for ((field, name) in listOf("GOOGLE_APP" to "app", "GOOGLE_KEY" to "key", "GOOGLE_PROJECT" to "project", "GOOGLE_SENDER" to "sender"))
            buildConfigField("String", field, "\"${setting("moonship.alerts.google.$name")}\"")
        buildConfigField("String", "ALERTS_RELAY", "\"$alertsRelay\"")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
            versionNameSuffix = "-dev"
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }
    // The libraries lie compressed in the package, which is half as large so. Android unpacks those of its own processor as it installs it.
    packaging {
        jniLibs {
            useLegacyPackaging = true
        }
    }
    lint {
        checkDependencies = true
        abortOnError = true
    }
}

dependencies {
    implementation(project(":bridge"))
    implementation(project(":terminal"))
    if (alertsRelay.isNotEmpty()) implementation(project(":push"))
    val compose = platform("androidx.compose:compose-bom:2026.12.00")
    implementation(compose)
    androidTestImplementation(compose)
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.11.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.window:window:1.5.1")
    implementation("androidx.webkit:webkit:1.18.0")
    implementation("androidx.camera:camera-camera2:1.7.0")
    implementation("androidx.camera:camera-lifecycle:1.7.0")
    implementation("androidx.camera:camera-view:1.7.0")
    implementation("com.google.zxing:core:3.5.4")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20261213")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    androidTestImplementation("androidx.window:window-testing:1.5.1")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}

abstract class AppLicenses : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val files: ConfigurableFileCollection
    @get:OutputDirectory abstract val assets: DirectoryProperty

    @TaskAction fun copyNotices() {
        // Each of the parts that are built of others' code has a file of that name.
        fun name(file: File) = if (file.name == "NOTICES.txt") "NOTICES-${file.parentFile.name}.txt" else file.name
        files.forEach { file -> file.copyTo(assets.file(name(file)).get().asFile, overwrite = true) }
    }
}

val appLicenses = tasks.register<AppLicenses>("appLicenses") {
    files.from(listOf("LICENSE", "LICENSE-UNICODE", "LICENSE-T3CODE", "LICENSE-ORCA", "draw/NOTICES.txt", "link/NOTICES.txt").map { rootDir.resolve("../$it") })
    assets.set(layout.buildDirectory.dir("generated/appLicenses"))
}
androidComponents.onVariants { variant ->
    variant.sources.assets?.addGeneratedSourceDirectory(appLicenses, AppLicenses::assets)
}

/** A newer Android (tried on API 37) compiles, as it installs an app, what a profile in its package names. The plugin puts that only where the app itself has to bring it to Android, which
 * then compiles by it in one of the next nights at a charger: after each update the app ran uncompiled until then. This is the same profile once more, where Android itself looks. */
abstract class InstalledProfile : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val compiled: ConfigurableFileCollection
    @get:OutputDirectory abstract val assets: DirectoryProperty

    @TaskAction fun copyProfile() {
        val to = assets.file("art-profile/baseline.prof").get().asFile.apply { parentFile.mkdirs() }
        // It is made for Android 12 and later in the first of these, and for those before it in the second.
        val packed = compiled.asFileTree.single { it.extension == "dm" && it.parentFile.name == "0" }
        ZipFile(packed).use { zip -> zip.getInputStream(zip.getEntry("primary.prof")).use { from -> to.outputStream().use(from::copyTo) } }
    }
}

androidComponents.onVariants(androidComponents.selector().withBuildType("release")) { variant ->
    val name = variant.name.replaceFirstChar(Char::uppercase)
    val profile = tasks.register<InstalledProfile>("embed${name}Profile") { compiled.from(tasks.matching { it.name == "compile${name}ArtProfile" }) }
    variant.sources.assets?.addGeneratedSourceDirectory(profile, InstalledProfile::assets)
}
