import org.gradle.process.ExecOperations
import javax.inject.Inject

plugins {
    id("com.android.library")
}

android {
    namespace = "com.bgnresearch.moonship.terminal"
    compileSdk = 37
    buildToolsVersion = "37.0.0"
    ndkVersion = "30.0.16248370"
    defaultConfig {
        minSdk = 26
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        consumerProguardFiles("consumer-rules.pro")
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    compileOnly("androidx.annotation:annotation:1.11.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
}

// Both variants use the optimized engine. Cargo's output and lock live here,
// separate from desktop, iOS and the other Android modules.
abstract class BuildTerminalNative @Inject constructor(
    private val process: ExecOperations
) : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sources: ConfigurableFileCollection
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE)
    abstract val ndkRevision: RegularFileProperty
    @get:Internal abstract val module: DirectoryProperty
    @get:LocalState abstract val cargoTarget: DirectoryProperty
    @get:OutputDirectory abstract val libraries: DirectoryProperty

    @TaskAction fun build() {
        val ndk = ndkRevision.get().asFile.parentFile
        val toolchain = ndk.resolve("toolchains/llvm/prebuilt").listFiles()
            ?.single { it.resolve("bin/clang").isFile || it.resolve("bin/clang.exe").isFile }
            ?: error("Missing LLVM toolchain in $ndk")
        val clang = toolchain.resolve("bin/clang").let { if (it.isFile) it else toolchain.resolve("bin/clang.exe") }
        val targets = mapOf("arm64-v8a" to "aarch64-linux-android", "x86_64" to "x86_64-linux-android")
        val cargo = cargoTarget.get().asFile
        process.exec {
            workingDir(module)
            commandLine("cargo", "build", "--release", "--locked", "--offline",
                "--manifest-path", "../../mobile/Engine/Cargo.toml", "--target-dir", cargo)
            targets.values.forEach { args("--target", it) }
        }
        for ((abi, triple) in targets) {
            val out = libraries.get().dir(abi).asFile.apply { mkdirs() }
            fun link(name: String, vararg parts: Any) = process.exec {
                workingDir(module)
                commandLine(clang, "--target=${triple}26", "-std=c17", "-O3", "-fPIC",
                    "-fvisibility=hidden", "-ffunction-sections", "-fdata-sections",
                    "-Wall", "-Wextra", "-Werror", "-shared", "-I../../mobile/Engine", *parts,
                    "-Wl,-soname,$name,--no-undefined,--exclude-libs,ALL,--gc-sections",
                    "-Wl,-z,relro,-z,now,-z,noexecstack,-z,max-page-size=16384,-z,common-page-size=16384",
                    "-llog", "-ldl", "-lm", "-o", out.resolve(name))
            }
            link("libmoonship_terminal.so", "src/main/cpp/terminal.c", cargo.resolve("$triple/release/libmoonship_mobile.a"))
            // What draws diagrams and formulas, a library of its own: its Rust catches a panic, the engine's
            // ends the app at one, and a linker would take one for the other. It is loaded as it is first asked.
            process.exec {
                workingDir(module)
                environment("ANDROID_NDK_HOME", ndk)
                environment("CARGO_TARGET_DIR", cargo.resolve("draw"))
                commandLine("sh", "../../tools/draw.sh", out, "android-${triple.substringBefore('-')}")
            }
            link("libmoonship_drawing.so", "src/main/cpp/draw.c", out.resolve("libmoonship_draw.so"))
        }
    }
}

val nativeLibraries = tasks.register<BuildTerminalNative>("buildTerminalNative") {
    module.set(layout.projectDirectory)
    ndkRevision.set(androidComponents.sdkComponents.ndkDirectory.map { it.file("source.properties") })
    val repo = layout.projectDirectory.dir("../..")
    sources.from(fileTree(repo) {
        include("Cargo.toml", "Cargo.lock", "crates/*/Cargo.toml", "crates/vt/src/**",
            "crates/moonship/src/app/boxes.rs", "crates/moonship/src/app/sprites.rs",
            "mobile/Engine/Cargo.toml", "mobile/Engine/MoonshipVT.h", "mobile/Engine/src/**",
            "draw/**", "tools/draw.sh", "tools/crate-notices.py")
    }, fileTree("src/main/cpp"))
    cargoTarget.set(layout.buildDirectory.dir("cargo"))
    libraries.set(layout.buildDirectory.dir("generated/terminalJni"))
}

androidComponents.onVariants { variant ->
    variant.sources.jniLibs?.addGeneratedSourceDirectory(nativeLibraries, BuildTerminalNative::libraries)
}
