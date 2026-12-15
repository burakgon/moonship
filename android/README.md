# Moonship for Android

This source preview connects to a Moonship computer over Direct or SSH. You can pair a computer, use its terminals, start an interactive agent, follow questions in the Inbox, preview a web app and record a short, silent clip of the page. The [comparison with iPhone](PARITY.md) lists which flows have been exercised, which need a physical device and which are still missing. It links each task to its code and tests.

Use a development device or emulator and a test account. Connecting a real computer gives this client terminal access. A debug build is for testing. No signing key, store build or production APK is included.

## Projects and workspaces

Tap the project name on a phone or use the Projects sidebar on a tablet. **Add project** saves a folder on the selected computer. A plain folder works. Git worktrees appear under their shared project. A workspace stays in Projects after you close its last terminal. Changing directories in a shell leaves its workspace in place. New tabs and splits start in the workspace folder.

Switch tabs by touch, Ctrl+Tab or Alt+number. **All terminals** also shows terminals in other workspaces. On a wide tablet, the side panels can stay open alongside a split. Tap a pane title to select it. The tab strip appears when another tab is outside the split. The right panel has files, Git changes, development servers and forwarded ports. With an older computer, Moonship groups live terminals by their first known folders. Update Moonship on that computer for saved workspaces, the board, GitHub tasks and bots.

While a new terminal opens, Moonship pauses input and ignores key presses, including Enter. Wait for the selected tab or pane to become ready before typing. If you switch to another tab, file or conversation during the pause, the new terminal opens in the background.

**Write a command** lets you review text before sending it. If a program treats line breaks as Return, Moonship shows the computer, terminal and text before a multiline paste. Choose **Cancel** to keep editing, or **Paste anyway** only if every line can run now. **Send anyway** also presses Return at the end. Programs using bracketed paste receive the lines together.

Switching tabs preserves your reading position in each live session. A terminal can return to the same row while it remains in history and the column count stays the same. A conversation returns to the earlier answer while it remains available. Choose **Back to live** or **Jump to latest message** to resume following new output. Reading positions stay in memory and expire with the session.

**Board** tracks each workspace on this computer. Long-press and drag a card to a stage or choose a stage from its menu. With a keyboard, use Tab to focus the card, Shift+F10 to access its menu and Enter to select a stage or open the workspace.

**Tasks** uses GitHub CLI on the selected computer to load issues and pull requests from a workspace’s GitHub origin. Wide tablets show a GitHub board with Open, Drafts, Closed and Merged columns. Switch to **List** to filter by status, or use the status filter directly on a phone. Both views share the same results. Select a card by touch or use Tab and Enter. Only confirming **Close issue** or **Reopen issue** changes GitHub. Pull requests are read-only.

Linking an item saves a local reference on the selected computer. Use the workspace’s menu in Projects or on the workspace board to unlink it, even if GitHub is unavailable or the item is outside the latest results.

**Bots** run in Ask mode with standing instructions for one workspace. They start in manual mode and keep their history on the computer. Unsent messages stay in memory on Android, separate for each bot and computer profile. If another client changes the bot or answers a question while you type, review the updated conversation before sending. Switching agents clears the unsent draft. If history fails to load, refresh it before sending or enabling a schedule. You can still pause an existing schedule.

A schedule starts after one full interval. The selected computer must be awake with Moonship’s Core running. The schedule can continue after you disconnect. After sleep or a restart, each bot may start at most one overdue run. A bot already working or waiting for your reply skips that interval. Editing a bot pauses its schedule. Choose only trusted programs. Custom agents run with your account’s permissions.

## Release notes

Open **Settings → About → What’s New** to check the installed Android version and build code, or search Settings for **version**. The notes are available offline. The shortcut at the top of Settings disappears when you open the notes for that build. A new version code brings it back.

Before updating, tap **Preview release notes** to compare your version with the latest public GitHub release and read the changes in Moonship. The external link opens the [official GitHub release](https://github.com/burakgon/moonship/releases/latest) in your browser. Downloads there are for Mac and Linux. The release includes the mobile source code.

Preview and **Try again** fetch public notes anonymously, following only the project’s HTTPS redirects. Moonship checks the version against the tag, limits the response to 32 KiB and 12 seconds, and displays plain text. It sends no profile or account details and keeps no downloaded copy. Leaving the preview cancels a pending request. Android never installs an update from this screen.

## Build

Use JDK 21 and the checked-in Gradle 9.9.4 wrapper. Install Android SDK platforms 37 and 37.2, Build Tools 37.0.0, NDK 30.0.16248370, Go 1.27.5 and Rust 1.100.1. Point `ANDROID_HOME` or an untracked `local.properties` at the SDK. The native modules build for 64-bit ARM and x86-64. The minimum Android API level is 26.

From the repository root, run

```sh
rustup target add --toolchain 1.100.1 aarch64-linux-android x86_64-linux-android
cd android
export RUSTUP_TOOLCHAIN=1.100.1
./gradlew :app:assembleDebug :app:testDebugUnitTest :bridge:testDebugUnitTest :terminal:testDebugUnitTest :app:lintDebug
```

For local development, `./gradlew :app:installDebug` installs the app on an attached test device. Open **Computers → Connect phone** on a Mac, then scan or paste the invitation on Android. Check the computer name and matching code on both screens before approving. SSH is also available. A Tailscale account is optional.

For a private APK handoff, increment `versionCode` in `app/build.gradle.kts` and check the workspace version in `../Cargo.toml`. Update the [English](app/src/main/res/values/releases.xml) and [Turkish](app/src/main/res/values-tr/releases.xml) notes and the [previous release label](app/src/main/kotlin/com/bgnresearch/moonship/ReleaseNotes.kt). Build from fresh module outputs and exercise **All terminals → Close** on the exact signed APK. An incremental Compose build once omitted a generated field used by this screen. The [Direct-to-SSH test](app/src/androidTest/kotlin/com/bgnresearch/moonship/ProjectNavigationTest.kt) closes a terminal, reconnects and reopens its workspace.

```sh
./gradlew --no-build-cache -Pkotlin.incremental=false :app:clean :bridge:clean :terminal:clean
./gradlew --no-build-cache -Pkotlin.incremental=false :app:assembleDebug :app:assembleDebugAndroidTest
```

Use `app/build/outputs/apk/debug/app-debug.apk` for both the device check and the handoff. Check its package ID, signature and version before updating an existing installation.

## Review a commit

With Moonship 0.15.0 or later on the computer, open **Changes** and
choose **Commit staged**. Review the computer, branch and staged
paths. Enter the message, then confirm on the review screen. If the
index changes, refresh before trying again. If the connection drops,
check **History** first. A commit stays on the selected computer.
See [Review and commit](../docs/projects.md#review-and-commit).

## Verify changes

- Run `python3 -I tools/check-parity.py` here to check that the comparison covers the Swift sources and links to existing evidence. The counts describe user tasks. A passing inventory check alone does not run the scenarios.
- Run [ReleaseNotesTest](app/src/androidTest/kotlin/com/bgnresearch/moonship/ReleaseNotesTest.kt) on a fresh private emulator with `-e fresh yes`. Its browser monitor captures the requested address without leaving Android. For the cold restart check, run `onlyOpeningTheNotesClearsTheSettingsShortcut`, then run `aReadReleaseRemainsSearchableAfterRestart` in a new process with `-e read yes` and the same data. After the Direct draft upgrade checks, run `theUpdatedAppReturnsToTheOriginalTerminalBeforeAndAfterReadingNotes` with `-e upgrade yes` while the same test host remains active.
- Release checks work offline by default. To verify the live GitHub feed, run `previewThePublishedReleaseThenReturnToInstalledNotes` with `-e fresh yes -e publicRelease X.Y.Z`. Use the current public version without the `v` prefix. To check a specific section as well, pass its exact heading with `-e heading "Section title"`.
- For tests that start an isolated Core, set `MOONSHIP_TEST_BIN` to an absolute path to a matching, freshly built desktop executable before running the Gradle tests.
- For [project navigation tests](app/src/androidTest/kotlin/com/bgnresearch/moonship/ProjectNavigationTest.kt), start [the disposable Linux emulator host](tools/emulator-host.sh) with `MOONSHIP_TEST_PROJECTS=1`. It creates a temporary repository, an offline GitHub CLI and local test agents. Use a clean test emulator and a fresh fixture per scenario. Copy the private invitation from `control/ready` into `cache/test-access` using `run-as com.bgnresearch.moonship.debug` on that emulator. Pass `-e fixture yes -e projects yes` to the instrumentation runner. For the compatibility check with a pre-Projects host, use `-e projects legacy`.
- The [continuity tests](app/src/androidTest/kotlin/com/bgnresearch/moonship/ProjectContinuityTest.kt) use that project setup. For the Keeper rejection check, add `MOONSHIP_TEST_ENROLL=1` and `-e enroll yes`. The two-computer scenario uses separate disposable hosts with distinct SSH keys and same-named checkouts at different absolute paths. Place the second host’s private invitation in `cache/test-second` and add `-e second yes`. Keep these temporary credentials out of logs and screenshots.
- To delay a new terminal while switching tabs or protecting an [agent draft](app/src/androidTest/kotlin/com/bgnresearch/moonship/WorktreeSessionTest.kt), enable both `MOONSHIP_TEST_PROJECTS=1` and `MOONSHIP_TEST_VIEWS=1` and pass `-e fixture yes -e projects yes -e views yes`. The agent draft case needs a tablet at least 1100 dp wide.
- For the [finger scrolling](app/src/androidTest/kotlin/com/bgnresearch/moonship/WorkspaceGestureTest.kt) and [keyboard](app/src/androidTest/kotlin/com/bgnresearch/moonship/KeyBarHostTest.kt) checks, use the same disposable setup with `MOONSHIP_TEST_VIEWS=1` and `-e fixture yes -e views yes`. Enable the on-screen keyboard on the test emulator. The [offline terminal fixture](tools/terminal-fixture.py) counts input at a rating prompt and can continue printing while you read earlier output.
- Read [the transport and engine notes](DEPENDENCIES.md) before changing the Go networking library or Rust terminal integration. Cross-device behavior follows [the product walkthrough](../docs/cross-platform.md) and the [mobile guide](../mobile/README.md).
