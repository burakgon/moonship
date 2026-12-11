# Moonship updates itself with the system's tools, trusting only BGN Research's signature

Users must not miss an update, and an update must not cost them a Terminal (ADR-0002). Rex and Ghostty both ship Sparkle for this. Sparkle is a third-party framework, which ADR-0001 rules out. So Moonship follows Sparkle's flow with the tools macOS ships: `/usr/bin/curl` fetches, `/usr/bin/ditto` unpacks and copies, `/usr/bin/codesign` checks.

## The flow

- **Looking.** The App asks a feed 5 seconds after it opens, then once a day. The feed is `update.txt` in the newest GitHub release, at a URL that never changes.
  - The feed holds `version` and `url` lines. Any other line is left for later versions, so the feed can grow without breaking an older App.
  - Only the request itself is sent, as with Ghostty: nothing about the user or the Mac.
- **Fetching.** The archive is fetched into `~/Library/Caches/com.bgnresearch.moonship/updates` and unpacked there.
- **Trust.** The unpacked app is installed only if `codesign --verify --deep --strict` finds that it satisfies the designated requirement of a Moonship.app signed with BGN Research's Developer ID: identifier `com.bgnresearch.moonship`, Apple's Developer ID chain, team `QCB78CL77T`. Its version must also be newer than the running one, read from its own signed Info.plist rather than from the feed.
  - A feed can therefore point only at a version BGN Research signed, and never at an older one.
  - No key of our own needs keeping beside the Developer ID.
- **Installing.** The new app is copied beside the running bundle and checked again there. Then the old bundle is renamed out and the new one renamed in. Then the Keeper and the Core hand off to it (ADR-0005), so every Terminal runs on in the new code. The App then opens anew from the new bundle.
- **Modes.** The settings' `updates` follows Ghostty's `auto-update`:
  - `download` (the default) fetches by itself and shows "Update to x.y.z" at the Sidebar's head. A click installs it, and so does quitting, so the next launch is of it.
  - `check` only tells.
  - `off` looks only when asked, through Check for Updates….
- **Builds that update by hand.** A build BGN Research did not sign never updates itself. Such a build, and only such a build, takes its feed and its requirement from `MOONSHIP_UPDATE_FEED` and `MOONSHIP_UPDATE_TRUST`, which is how the tests run the whole flow on bundles signed ad hoc. A signed build never reads them, so no environment can lead it to install anything else.

## Considered options

- **Sparkle**, as Rex and Ghostty ship it: proven, with its own EdDSA-signed feeds. It is a framework of someone else's code in the bundle (ADR-0001).
- **An EdDSA key of our own**, as Sparkle has: a second secret to keep and rotate. The Developer ID already proves who made a version, and Apple's notarization checks it.
- **NSURLSession** through our own bindings, rather than curl: it needs Objective-C blocks, which the bindings do not have yet. curl is the system's, and the archive is checked whoever fetched it.
