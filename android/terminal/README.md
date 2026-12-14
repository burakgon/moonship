# Moonship Android terminal

`:terminal` is an Android View library for API 26 and later. It uses the same
[mobile engine](../../mobile/Engine/MoonshipVT.h) and [VT parser](../../crates/vt)
as the iOS app. The library owns rendering, gestures, input encoding and local
scrollback. The host owns the connection, target identity, screen lifetime,
remote operations and permission to resize or send bytes.

## Bind a pane

Use `com.bgnresearch.moonship.terminal`. Create one `TerminalScreen` for a stream
and keep it across view recreation. All screen and view operations, including
search cancellation and history completions, run on the Android main thread.
Perform transport I/O off the main thread and deliver ordered packets to
`screen.feed(bytes)`. It invalidates every attached view.

```kotlin
val live = TerminalScreen(columns, rows, first = firstRow,
    history = if (rawShell) TerminalHistory.FULL else TerminalHistory.RECENT)

fun receive(packet: ByteArray) {
    val output = live.feed(packet)
    if (rawShell && output.replies.isNotEmpty()) sendReply(output.replies)
    output.clipboard?.let { offerClipboardToUser(it) }
}

val pane = TerminalView(context).apply {
    callbacks = sessionCallbacks
    screen = live
    inputEnabled = canWrite
}
```

Handle replies and OSC 52 offers for the initial packet too. Direct manages
its own terminal replies. For a full refresh, feed a new screen before binding
it. Use `next.restorePrompts(live)` only for the same stream and width. After
rebinding all consumers, call `live.close()` on the old screen. `pane.release()`
unbinds the view without closing the screen.

### Compose

The library has no Compose dependency. Keep one stable `TerminalCallbacks`
instance per target. Replacing that object ends the input session. The
following example assumes the host has verified the selected connection and
supplies a stable target identity, the matching screen and a write gate.

```kotlin
@Composable
fun TerminalPane(
    target: Any,
    callbacks: TerminalCallbacks,
    live: TerminalScreen?,
    canWrite: Boolean,
    waitingForFirstGrid: Boolean,
    modifier: Modifier = Modifier,
) {
    key(target) {
        AndroidView(
            factory = { TerminalView(it) },
            modifier = modifier,
            onReset = { it.release() },
            onRelease = { it.release() },
            update = { pane ->
                val enabled = canWrite || waitingForFirstGrid
                if (!enabled) pane.inputEnabled = false
                pane.callbacks = callbacks
                if (waitingForFirstGrid) pane.awaitingScreen = true
                pane.screen = live
                if (!waitingForFirstGrid) pane.awaitingScreen = false
                pane.inputEnabled = enabled
            },
        )
    }
}
```

* Set `waitingForFirstGrid` only for a connected, verified target waiting for
  its first complete grid. Set this flag before enabling input. Bind the
  matching grid before clearing the flag. The view encodes deferred input
  against the final modes, then warms adjacent history.
* On disconnect, cancellation or a target switch, disable input and call
  `cancelInput()` synchronously, before a later composition or reconnect.
  Clear `awaitingScreen` after cancelling. A nonempty discarded batch triggers
  `onInputRejected()` once. The opt-in limit is one second from first input,
  32 commands or 16 KiB of UTF-8. Pointer and wheel events never wait.
* For an overview set `previewOnly = true` before binding the screen. A tap
  calls `onActivate()`. Previews do not request focus, report a size, send
  input or load history.

## Host callbacks and controls

* `onSize` provides rows, columns, cell dimensions in pixels and 24-bit RGB
  colors. The host decides when to claim and resize. Reading history defers
  size reports. `TerminalStyle` configures the typeface, spacing, palette,
  caret, motion and haptics.
* `onWrite(bytes, wheel)` returns whether the current session accepted the
  packet. Check session identity and connection state on every write. The
  view never retries rejected writes. Route the key strip through `sendKey`
  and `paste` to use the same gate and mode handling as the keyboard.
  `TerminalScreen.key`, `paste` and `mouse` only encode bytes.
* Use `requestKeyboard()` after explicit activation. Return true from
  `onShortcut` only for a shortcut the host consumed. Pinch coordinates
  are view-local pixels. Swipe direction names the destination pane. Send
  `ACTION_CANCEL` if the parent intercepts a gesture.
* Treat `onLink` as an untrusted user-selected URL. Validate the scheme and
  show the destination before opening. The shared URL heuristic can join a
  bare token after a full-width line. Explicit OSC 8 links provide their
  own destination. `onCopy` reports a user-initiated Android clipboard copy.
* Use `FULL` for local history, `RECENT` for remote scrollback and `NONE` for
  snapshots. Return `TerminalPage(top, start, end, bytes)` or null to each
  `onRequestHistory` completion. The bytes describe one viewport at the
  current grid dimensions. `end` is the live first row. An expired request
  may return the earliest available row as `top`.
* Absolute row IDs are nonnegative `Long` values. Columns are zero-based and
  selection endpoints are inclusive. Use `scrollToRow`, `jumpPrompt`,
  `showMatch` and `scrollToBottom` for navigation. `screen.find` searches
  local history in slices. Close the returned operation to cancel. The host
  handles remote search, motion and copy outside retained history.

## Build and verify

Use the repository Android wrapper, JDK 17, SDK 37, build tools 37.0.0,
NDK 30.0.16248370 and Rust 1.100.1 with `aarch64-linux-android` and
`x86_64-linux-android` installed. Keep the workspace manifests, lockfile,
`mobile/Engine` and `crates` available. Both AAR variants build the
optimized engine with offline, locked Cargo and package 16 KiB-aligned
native libraries. The app may require additional SDK platforms.

```sh
cd android
./gradlew :terminal:assembleDebug :terminal:assembleRelease :terminal:test \
  :terminal:lintDebug :terminal:lintRelease :terminal:assembleDebugAndroidTest
```

The instrumented suite contains its own Activity. Set `ANDROID_SERIAL` to an
isolated test emulator before running it.

```sh
adb -s "$ANDROID_SERIAL" install -r -t \
  terminal/build/outputs/apk/androidTest/debug/terminal-debug-androidTest.apk
adb -s "$ANDROID_SERIAL" shell am instrument -w -r -e metrics true -e capture true \
  com.bgnresearch.moonship.terminal.test/androidx.test.runner.AndroidJUnitRunner
```

Both instrumentation options are optional. `capture` writes dark and light
specimens to the test app cache. `metrics` reports CPU recording times and
window FrameMetrics separately. Emulator measurements depend on the host,
window size and graphics backend. They cannot guarantee a device frame rate.
