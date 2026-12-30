import java.security.MessageDigest
import org.gradle.process.ExecOperations
import javax.inject.Inject

plugins {
    id("com.android.library")
}

android {
    namespace = "com.bgnresearch.moonship.bridge"
    compileSdk = 37
    buildToolsVersion = "37.0.0"
    ndkVersion = "30.0.16248370"

    defaultConfig {
        minSdk = 26
        consumerProguardFiles("consumer-rules.pro")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    implementation("androidx.media3:media3-container:1.11.1")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20261213")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
}

// This process is independent of the desktop workspace. Android does not
// expose a raw, client-authenticated QUIC stream via Cronet. The road to the
// computers (ADR-0087) is written in Rust, and lies in the same library.
abstract class BuildTransport @Inject constructor(
    private val process: ExecOperations
) : DefaultTask() {
    @get:InputDirectory @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val source: DirectoryProperty
    /** The person's Tailscale network, which the iPhone app has as well. */
    @get:InputDirectory @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val network: DirectoryProperty
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val road: ConfigurableFileCollection
    @get:Internal abstract val module: DirectoryProperty
    @get:LocalState abstract val cargo: DirectoryProperty
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE)
    abstract val ndk: RegularFileProperty
    @get:OutputDirectory abstract val libraries: DirectoryProperty

    @TaskAction fun build() {
        val tools = ndk.get().asFile.parentFile.resolve("toolchains/llvm/prebuilt")
            .listFiles()?.single { it.resolve("bin/clang").isFile || it.resolve("bin/clang.exe").isFile }
            ?: error("Install the Android NDK")
        val name = "libmoonship_link.so"
        val tags = network.file("tags.txt").get().asFile.readText().trim().removePrefix("ios,")
        // Go knows nothing of a header outside of its own folder: by this word it sees that there is another one.
        val header = module.get().file("../../link/phone/include/moonship_link.h").asFile.readBytes()
        val edition = MessageDigest.getInstance("SHA-256").digest(header).take(8).joinToString("") { "%02x".format(it) }
        for ((abi, arch, triple) in listOf(
            Triple("arm64-v8a", "arm64", "aarch64-linux-android"),
            Triple("x86_64", "amd64", "x86_64-linux-android"),
        )) {
            val clang = tools.resolve("bin/${triple}26-clang")
            val output = temporaryDir.resolve(name)
            val archive = temporaryDir.resolve(abi)
            process.exec {
                workingDir(module)
                environment("ANDROID_NDK_HOME", ndk.get().asFile.parentFile)
                environment("CARGO_TARGET_DIR", cargo.get().asFile)
                commandLine("sh", "../../tools/link.sh", archive, "android-${triple.substringBefore('-')}")
            }
            process.exec {
                workingDir(source)
                environment(mapOf(
                    "GOOS" to "android", "GOARCH" to arch, "CGO_ENABLED" to "1",
                    "CC" to (if (clang.isFile) clang else File("$clang.cmd")).absolutePath,
                    "GOWORK" to "off",
                    "CGO_CFLAGS" to "-O2 -g -DMOONSHIP_LINK_EDITION=$edition",
                    "CGO_LDFLAGS" to "-L$archive",
                ))
                val link = "-Wl,-soname,$name,-z,relro,-z,now,-z,noexecstack,-z,max-page-size=16384,-z,common-page-size=16384,--exclude-libs,ALL"
                commandLine("go", "build", "-mod=readonly", "-buildvcs=false", "-trimpath",
                    "-tags", tags, "-buildmode=c-shared", "-ldflags=-s -w -buildid= -extldflags=$link", "-o", output, ".")
            }
            output.copyTo(libraries.get().file("$abi/$name").asFile, overwrite = true)
        }
    }
}

val transport = tasks.register<BuildTransport>("buildTransport") {
    source.set(layout.projectDirectory.dir("src/main/go"))
    network.set(rootProject.layout.projectDirectory.dir("../tailnet"))
    module.set(layout.projectDirectory)
    road.from(fileTree(layout.projectDirectory.dir("../..")) { include("link/**", "tools/link.sh", "tools/crate-notices.py") })
    // Not in this module's own: what is compiled of the road stays where the
    // module is built from nothing. Cargo sees by itself what changed of it.
    cargo.set(rootProject.layout.buildDirectory.dir("road"))
    ndk.set(androidComponents.sdkComponents.ndkDirectory.map { it.file("source.properties") })
    libraries.set(layout.buildDirectory.dir("generated/linkJni"))
}

androidComponents.onVariants { variant ->
    variant.sources.jniLibs?.addGeneratedSourceDirectory(transport, BuildTransport::libraries)
}

val testBinary = providers.environmentVariable("MOONSHIP_TEST_BIN")
val testTabs = providers.environmentVariable("MOONSHIP_TEST_TABS").orElse("auto")
val testReview = providers.environmentVariable("MOONSHIP_TEST_REVIEW").orElse("auto")
val testOverview = providers.environmentVariable("MOONSHIP_TEST_OVERVIEW").orElse("auto")
val testDocuments = providers.environmentVariable("MOONSHIP_TEST_DOCS").orElse("auto")
tasks.withType<Test>().configureEach {
    inputs.file(rootProject.file("tools/agent-history.py"))
    if (testBinary.isPresent) {
        inputs.property("testTabs", testTabs)
        environment("MOONSHIP_TEST_TABS", testTabs.get())
        inputs.property("testReview", testReview)
        environment("MOONSHIP_TEST_REVIEW", testReview.get())
        inputs.property("testOverview", testOverview)
        environment("MOONSHIP_TEST_OVERVIEW", testOverview.get())
        inputs.property("testDocuments", testDocuments)
        environment("MOONSHIP_TEST_DOCS", testDocuments.get())
        inputs.file(testBinary)
        inputs.file(rootProject.file("tools/agent-fixture.sh"))
        outputs.upToDateWhen { false }
        environment("MOONSHIP_TEST_BIN", testBinary.get())
    }
}
