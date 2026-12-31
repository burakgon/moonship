//! Android's emulators: which there are, how each is begun and ended, and the
//! channel by which one shows its screen and takes a finger. All of it is
//! Google's own (`emulator`, `adb`), found where Android Studio puts it.
pub mod create;
pub mod emulator;
mod grpc;
mod proto;
pub mod record;
pub mod sdk;
mod token;
