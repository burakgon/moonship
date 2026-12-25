# Moonship updates itself with the system's tools, trusting only BGN Research's signature

Users must not miss an update, and an update must not cost them a Terminal (ADR-0002). Rex and Ghostty both ship Sparkle for this. Sparkle is a third-party framework, which ADR-0001 rules out. Moonship uses the tools macOS ships. `curl` fetches the feed and packages, `openssl` computes SHA-256, `tar` and `ditto` unpack and copy, and `codesign` checks the result.

## The flow

- **Looking.** The App asks a feed 5 seconds after it opens, then once a day. The feed is `update.txt` in the newest GitHub release, at a URL that never changes.
  - The feed keeps `version` and the ZIP `url` for every client. Starting in 0.1.13 the App also reads `xz` and `delta` lines. Older clients skip them.
  - Only the request itself is sent, as with Ghostty: nothing about the user or the Mac.
- **Fetching.** The App and CLI try a matching delta, the full tar.xz, then the ZIP. Each is unpacked in a fresh private directory under `~/Library/Caches/com.bgnresearch.moonship/updates`. One that is not to be had, or fails the digest, reconstruction or signature check, is discarded and the next one tried.
  - **A download ends because nothing comes any more, never because it takes long**: for a minute less than a kilobyte a second. A clock that ends it after some minutes means that an update never arrives on a slow line, however often it is tried.
  - **The next try goes on where it ended**, also after Moonship was quit. What came is kept in the cache under the digest of its file, a ZIP’s under its version, so that nothing of another version is ever added to it. It is thrown away only where size, digest or signature say that it is wrong. For a line that broke no larger package is begun, and a version that came whole is not fetched twice.
  - `curl` hands what comes to Moonship, which writes the file: a `curl` left behind by a Moonship that ended ends too, and never writes beside the next one. Moonship tries again itself, because `curl --retry` first throws away what that run had brought.
  - The program for another computer (ADR-0020) and a model to hear with (ADR-0045) come the same way.
- **Trust.** The unpacked app is installed only if `codesign --verify --deep --strict` finds that it satisfies the designated requirement of a Moonship.app signed with BGN Research's Developer ID: identifier `com.bgnresearch.moonship`, Apple's Developer ID chain, team `QCB78CL77T`. The version in the signed Info.plist must match the requested version and be newer than the running one.
  - A feed can therefore point only at a version BGN Research signed, and never at an older one.
  - No key of our own needs keeping beside the Developer ID.
- **Installing.** The new app is copied beside the running bundle and checked again there. Immediately before replacement, the version on disk must still match the running client. A window left open during a separate upgrade can otherwise install an older download on quit. Then the old bundle is renamed out and the new one renamed in. The Keeper and the Core hand off to it (ADR-0005), so every Terminal runs on in the new code. The App then opens anew from the new bundle.
- **Modes.** The settings' `updates` follows Ghostty's `auto-update`:
  - `download` (the default) fetches by itself and shows the new version beside Add computer. A click opens the preview. Install now starts the installation. Quitting also installs a ready update.
  - `check` only tells.
  - `off` looks only when asked, through Check for Updates….
- **Builds that update by hand.** A build BGN Research did not sign never updates itself. Such a build, and only such a build, takes its feed and its requirement from `MOONSHIP_UPDATE_FEED` and `MOONSHIP_UPDATE_TRUST`, which is how the tests run the whole flow on bundles signed ad hoc. A signed build never reads them, so no environment can lead it to install anything else.

Windows older than 0.15.6 lack the final check on Mac. On Handoff, the new Core moves the unpacked directory of an older queued package to `superseded` inside the update cache. Its version must agree with its cache directory. The old window can no longer find that download on quit. A Finder copy alone does not run Handoff. Quit an older client before replacing it by hand.

## Release notes

From 0.15.5, **What’s New** shows the installed version and recent entries from [CHANGELOG.md](../../CHANGELOG.md) without a network request. The version at the foot of the sidebar marks unread notes. Opening them writes only the version to `release-read` beside the local restore file. No dialog takes focus on launch.

**Check for Updates** or opening an update notice starts a review. The App requests the `release-notes.md` asset for that numeric GitHub tag in the background. The plain text must fit in 32 KiB and describe the exact offered version. Links, installers and commands cannot come from it. If notes are missing or invalid, the reviewer can retry, open that tag on GitHub or continue through the same verified installer. The default selection closes the review. Save edits and finish drafts to enable an immediate restart.

To release, prepend a section to the changelog with a heading like `## 1.2.3 · 2026-12-15`, third-level subheadings and one dash-prefixed line per change. Run `python3 -I tools/release-notes.py 1.2.3` to review the text. The packaging script exports this section for the release body and includes the asset alongside the update manifests. Keep the Linux manifest and signature unchanged.

## Smaller downloads

The `xz` line gives the size in bytes, SHA-256 and URL. A `delta` line starts with the installed version and the SHA-256 of its signed executable, followed by the same three fields for the patch. A different build of the same version skips the patch. These checks catch incompatible and incomplete downloads. The Developer ID signature establishes trust.

A delta updates a disposable copy of the installed bundle. It needs no previous archive. The inflated stream starts with `MSD1`. Give an incompatible format a new marker so older decoders reject it and fetch a full archive. Each record identifies an existing regular file by the SHA-256 of its relative path, gives its final length and replaces selected 64 KiB blocks. The decoder rejects links, repeated targets, overlapping blocks and holes. It caps the transfer at 48 MiB and the inflated data at 96 MiB; up to 0.34.0 at 16 and 32, which a change of all of Moonship's own programs at once does not meet. `tools/update-delta.py` reads the caps of the version an update starts from out of its tag.

`tools/update-delta.py` considers the three most recent release tags with delta support. It downloads each published ZIP, checks its signature and version, and skips layout changes and large updates. Before advertising a patch it applies it with the Rust decoder, compares every file, link and mode with the new release and verifies the signature and notarization ticket. The release also tests an update with the full archives absent and a terminal running.

## Considered options

- **Sparkle**, as Rex and Ghostty ship it: proven, with its own EdDSA-signed feeds. It is a framework of someone else's code in the bundle (ADR-0001).
- **An EdDSA key of our own**, as Sparkle has: a second secret to keep and rotate. The Developer ID already proves who made a version, and Apple's notarization checks it.
- **NSURLSession** through our own bindings, rather than curl: it needs Objective-C blocks, which the bindings do not have yet. curl is the system's, and the archive is checked whoever fetched it.
