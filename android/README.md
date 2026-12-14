# Moonship for Android

This source preview connects to a Moonship computer over Direct or SSH. You can pair a computer, use its terminals, start an interactive agent, follow questions in the Inbox, preview a web app and record a short, silent clip of the page. The [comparison with iPhone](PARITY.md) lists which flows have been exercised, which need a physical device and which are still missing. It links each task to its code and tests.

Use a development device or emulator and a test account. Connecting a real computer gives this client terminal access. A debug build is for testing. No signing key, store build or production APK is included.

## Build

Use JDK 21 and the checked-in Gradle 9.9.4 wrapper. Install Android SDK platforms 37 and 37.2, Build Tools 37.0.0, NDK 30.0.16248370, Go 1.27.5 and Rust 1.100.1. Point `ANDROID_HOME` or an untracked `local.properties` at the SDK. The native modules build for 64-bit ARM and x86-64. The minimum Android API level is 26.

From the repository root, run

```sh
rustup target add --toolchain 1.100.1 aarch64-linux-android x86_64-linux-android
cd android
export RUSTUP_TOOLCHAIN=1.100.1
./gradlew :app:assembleDebug :app:testDebugUnitTest :bridge:testDebugUnitTest :terminal:testDebugUnitTest :app:lintDebug
```

On an attached test device, run `./gradlew :app:installDebug` from this directory. To try the app, open **Computers → Connect phone** on a Mac, then scan or paste the invitation on Android. Check the computer name and matching code on both screens before approving. SSH is also available. A Tailscale account is optional.

## Verify changes

- Run `python3 -I tools/check-parity.py` here to check that the comparison covers the Swift sources and links to existing evidence. The counts describe user tasks. A passing inventory check alone does not run the scenarios.
- For tests that start an isolated Core, set `MOONSHIP_TEST_BIN` to an absolute path to a matching, freshly built desktop executable before running the Gradle tests.
- Read [the transport and engine notes](DEPENDENCIES.md) before changing the Go networking library or Rust terminal integration. Cross-device behavior follows [the product walkthrough](../docs/cross-platform.md) and the [mobile guide](../mobile/README.md).
