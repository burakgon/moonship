# A Whisper model is heard by a helper program built from whisper.cpp

0.30 lets a person hear their speech with a model downloaded to the computer, on a Mac or a Linux computer, as T3 Code and Orca do. Moonship has no third-party crates (ADR-0001), and a model of speech needs an engine: tens of thousands of lines of C and C++ that run it on Metal, a graphics card or the processor.

From 0.30:

- **The engine is whisper.cpp** (MIT License, with the ggml library in it), pinned to one release, v1.9.6. Its source archive is fetched once into `target/whisper` and checked by its SHA-256 before anything is built from it. `tools/hear.sh` builds it with the system's clang on a Mac, or with Zig for Linux, from a list of its sources that belongs to that release: an archive of another release stops the build. No cmake.
- **It runs as a helper program, `moonship-hear`, never in Moonship's own process.** About 450 lines of ours (`hear/moonship-hear.cpp`) over whisper.cpp read lines and sound on standard input and write JSON lines on standard output. The process that hears starts it: the window here, a bridge's host for another computer. It is started with an empty environment and only the paths of the two models it is given, and it is let go after five minutes of rest.
- **It is shipped with Moonship:** `Contents/Helpers/moonship-hear` in a Mac's bundle, signed and notarized with it, with Metal; and `bin/moonship-hear` in the Linux package, on the processor. Its notice goes with it (`LICENSE-whisper.cpp.txt`).
- **The models are downloaded by the person, never shipped**: Whisper's, from the whisper.cpp project on Hugging Face, and Silero, the silence detector (both MIT), each pinned to one commit and checked by the SHA-256 that Hugging Face publishes for the file. A file whose hash differs is thrown away, never named as the model.
- **Silence is never given to Whisper**, which invents words over it: Silero decides what is speech.

## Considered options

- **Linking whisper.cpp into Moonship's own program.** A crash in the engine, or a model that does not read, would end every window and the Core with it (Moonship is built with `panic = "abort"`, and C++ has no catching across the boundary). The program would grow by the engine on every computer, servers too. Building C++ inside Cargo would need a build script and a compiler on every computer that builds Moonship.
- **Loading a library downloaded on first use, as T3 Code does with audio.cpp** (16 to 49 MB per platform). That is one more place code is fetched from at run time, and a library is linked code all the same.
- **audio.cpp or transcribe-cpp, the engines of T3 Code and Orca,** which run Parakeet, Nemotron and others besides Whisper, some of them streaming. Their C APIs still move, and their builds and licences are a wave's work of their own.
- **A server program such as whisper.cpp's `whisper-server` over HTTP.** It is a second network listener on the computer, for something one pipe does.
- **This one** (chosen).

## Consequences

- Whisper does not stream. While one talks, the helper hears the words not yet settled again about once a second. Where the computer cannot do that fast enough it says so, and words come when a stretch of speech ends.
- The Mac's helper compiles Metal's kernels when it first loads a model: a few seconds, once per load.
- The Linux helper runs on the processor this wave. It is built for processors with AVX2; one without it stops the helper at once, and Moonship says why. Vulkan and CUDA need headers and toolkits that the release's builds do not have.
- A Linux arm64 helper is built by `tools/hear.sh`, but no package carries it yet; a server installed by a bridge has none and hears with no model.
- A new whisper.cpp release is a change of the pin, its hash and the list of sources in `tools/hear.sh`, read against its CMake files.
