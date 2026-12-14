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

// This process is independent of Cargo and the desktop workspace. Android
// does not expose a raw, client-authenticated QUIC stream via Cronet.
abstract class BuildTransport @Inject constructor(
    private val process: ExecOperations
) : DefaultTask() {
    @get:InputDirectory @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val source: DirectoryProperty
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE)
    abstract val ndk: RegularFileProperty
    @get:OutputDirectory abstract val libraries: DirectoryProperty

    @TaskAction fun build() {
        val tools = ndk.get().asFile.parentFile.resolve("toolchains/llvm/prebuilt")
            .listFiles()?.single { it.resolve("bin/clang").isFile || it.resolve("bin/clang.exe").isFile }
            ?: error("Install the Android NDK")
        val name = "libmoonship_link.so"
        for ((abi, arch, triple) in listOf(
            Triple("arm64-v8a", "arm64", "aarch64-linux-android"),
            Triple("x86_64", "amd64", "x86_64-linux-android"),
        )) {
            val clang = tools.resolve("bin/${triple}26-clang")
            val output = temporaryDir.resolve(name)
            process.exec {
                workingDir(source)
                environment(mapOf(
                    "GOOS" to "android", "GOARCH" to arch, "CGO_ENABLED" to "1",
                    "CC" to (if (clang.isFile) clang else File("$clang.cmd")).absolutePath,
                    "GOWORK" to "off",
                ))
                val link = "-Wl,-soname,$name,-z,relro,-z,now,-z,noexecstack,-z,max-page-size=16384,-z,common-page-size=16384"
                commandLine("go", "build", "-mod=readonly", "-buildvcs=false", "-trimpath",
                    "-buildmode=c-shared", "-ldflags=-s -w -buildid= -extldflags=$link", "-o", output, ".")
            }
            output.copyTo(libraries.get().file("$abi/$name").asFile, overwrite = true)
        }
    }
}

val transport = tasks.register<BuildTransport>("buildTransport") {
    source.set(layout.projectDirectory.dir("src/main/go"))
    ndk.set(androidComponents.sdkComponents.ndkDirectory.map { it.file("source.properties") })
    libraries.set(layout.buildDirectory.dir("generated/linkJni"))
}

// The two clients must return precisely the same projection of a local chat.
// The reference host readers are inert raw string literals. Sharing those
// literals avoids maintaining a second implementation of the redaction rules.
@CacheableTask
abstract class MobileReaders : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.NAME_ONLY)
    abstract val source: ConfigurableFileCollection
    @get:OutputDirectory abstract val generated: DirectoryProperty

    @TaskAction fun generate() {
        fun blocks(file: String, count: Int): List<String> {
            val input = source.files.single { it.nameWithoutExtension == file }.readText().replace("\r\n", "\n")
            val raw = Regex("#\"\"\"\\n(.*?)\\n *\"\"\"#", RegexOption.DOT_MATCHES_ALL)
            return raw.findAll(input).map { match ->
                val body = match.groupValues[1].trimIndent()
                check("\\#" !in body && body.isNotBlank()) { "Expected a plain reader literal in $file" }
                body + "\n"
            }.toList().also { check(it.size == count) { "Review updated mobile reader in $file" } }
        }
        val discovery = blocks("AgentFiles", 1).single()
        val (projection, history) = blocks("ConversationReader", 2)
        val (database, openCode) = blocks("OpenCodeReader", 2)
        val usage = blocks("AgentUsage", 1).single()
        val (relay, helper) = blocks("ChromiumTools", 2)
        val scripts = mapOf(
            "CHROMIUM_RELAY" to relay,
            "CHROMIUM_HELPER" to helper,
            "USAGE" to discovery + usage,
            "HISTORY" to discovery + projection + history,
            "DATABASE" to database + projection + openCode,
        )
        val output = generated.file("com/bgnresearch/moonship/bridge/MobileReaders.kt").get().asFile
        output.parentFile.mkdirs()
        output.printWriter(Charsets.UTF_8).use { writer ->
            writer.println("package com.bgnresearch.moonship.bridge\n\ninternal object MobileReaders {")
            for ((name, body) in scripts) {
                val literal = body.replace("\\", "\\\\").replace("\"", "\\\"")
                    .replace("\n", "\\n").replace("$", "\\$")
                writer.println("    const val $name = \"$literal\"")
            }
            writer.println("}")
        }
    }
}

val mobileReaders = tasks.register<MobileReaders>("mobileReaders") {
    val folder = rootDir.resolve("../mobile/Bridge/Sources/MoonshipBridge")
    source.from(listOf("AgentFiles", "AgentUsage", "ConversationReader", "OpenCodeReader", "ChromiumTools")
        .map { folder.resolve("$it.swift") })
    generated.set(layout.buildDirectory.dir("generated/mobileReaders"))
}

androidComponents.onVariants { variant ->
    variant.sources.kotlin!!.addGeneratedSourceDirectory(mobileReaders, MobileReaders::generated)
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
