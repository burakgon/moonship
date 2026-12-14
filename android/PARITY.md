# Android and iPhone feature comparison

A row describes an outcome on the iPhone and its Android equivalent. Check
the named Swift sources and the [iOS user guide](../mobile/README.md) when
changing behavior. [The iPhone UI tests](../mobile/UITests/Flows.swift),
[Bridge tests](../mobile/Bridge/Tests), [app tests](../mobile/AppTests)
and the [cross-platform walkthrough](../docs/cross-platform.md) define
the comparison scenarios. The initial inventory covers Moonship 0.10.0.

**Present** means an Android check exercised the named path. **Unverified**
means the implementation exists and still needs that check. **Partial**
identifies narrower support in the evidence column. **Missing** means no
working Android path yet. An emulator check cannot establish physical device
latency, battery impact or watch interoperability.

## Connect a computer

| ID | User task and acceptance conditions | iOS source | Android | Evidence or gap |
|---|---|---|---|---|
| C01 | Start from the welcome screen, choose Direct first, SSH or desktop, cancel without saving a profile | [Orbit](../mobile/App/Orbit.swift), [MoonshipApp](../mobile/App/MoonshipApp.swift) | Missing | — |
| C02 | Scan a QR code, paste or import a connection card, handle camera denial and malformed or expired codes, confirm computer and account | [Pairing](../mobile/App/Pairing.swift), [PairingFlow](../mobile/App/PairingFlow.swift), [Profiles](../mobile/App/Profiles.swift) | Partial | [Card validation](bridge/src/test/kotlin/com/bgnresearch/moonship/bridge/PairingTest.kt) covers v1 and v2 including unsafe labels, ports and expiry. Import UI pending. |
| C03 | Direct invitation, pinned TLS 1.3 over QUIC, P-256 challenge, six-digit comparison, Mac approval and final receipt before storing the grant | [Invitation](../mobile/Bridge/Sources/MoonshipLink/Invitation.swift), [Identity](../mobile/Bridge/Sources/MoonshipLink/Identity.swift), [DirectStream](../mobile/Bridge/Sources/MoonshipLink/DirectStream.swift) | Partial | [QUIC tests](bridge/src/main/go/direct_test.go) exercise an ephemeral peer, signature, receipts and wrong pin. Mac integration pending. |
| C04 | Pin account, host and installation on regular Direct streams, expire or revoke grants, check latency and use optional address override | [DirectAccess](../mobile/App/DirectAccess.swift), [DirectSettings](../mobile/App/DirectSettings.swift), [Wire](../mobile/Bridge/Sources/MoonshipLink/Wire.swift) | Partial | Mutual TLS and separate channels exercised in [Direct tests](bridge/src/main/go/direct_test.go). Management UI pending. |
| C05 | Prefer Direct after verified SSH sign-in, switch Automatic, Direct only or SSH only, revoke on Mac or forget locally | [DirectAccess](../mobile/App/DirectAccess.swift), [DirectSettings](../mobile/App/DirectSettings.swift) | Missing | — |
| C06 | Manual SSH address, user, IPv6, nonstandard port, host fingerprint review before authentication, reject changed keys | [Pairing](../mobile/App/Pairing.swift), [SSH](../mobile/Bridge/Sources/MoonshipBridge/SSH.swift) | Partial | [SSH tests](bridge/src/main/go/ssh_test.go) assert zero credential attempts on unknown or changed keys. UI pending. |
| C07 | Password, imported Ed25519 or P-256, generated key and authorized-key export, remember login only on request | [Profiles](../mobile/App/Profiles.swift), [SSH](../mobile/Bridge/Sources/MoonshipBridge/SSH.swift) | Partial | [Android 17 native tests](bridge/src/androidTest/kotlin/com/bgnresearch/moonship/bridge/NativeTransportTest.kt) cover generated keys, public export and restored credentials. Secure vault pending. |
| C08 | Jump host or SOCKS5, HTTP CONNECT or HTTPS CONNECT proxy, verify each hop and chain | [Routes](../mobile/Bridge/Sources/MoonshipBridge/Routes.swift), [SSH](../mobile/Bridge/Sources/MoonshipBridge/SSH.swift) | Partial | [Proxy tests](bridge/src/main/go/ssh_test.go) check early SSH bytes and SOCKS downgrade rejection. Jump and HTTPS integration pending. |
| C09 | Add an alternate route to the same account, retain a saved alternative, LAN without VPN and optional Tailscale | [Pairing](../mobile/App/Pairing.swift), [Routing](../mobile/App/Routing.swift) | Missing | — |
| C10 | Search saved computers across fields, edit details, change login, launch automatically, disconnect, confirm removal | [PreferencesView](../mobile/App/PreferencesView.swift), [Profiles](../mobile/App/Profiles.swift), [Fleet](../mobile/App/Fleet.swift) | Missing | — |
| C11 | On-demand LAN discovery for Moonship, SSH or VNC via Android NSD with Android 17 permission handling | [Nearby](../mobile/App/Nearby.swift), [DiscoverComputers](../mobile/App/DiscoverComputers.swift) | Missing | — |
| C12 | On-demand Tailscale directory over paired Direct, verified SSH or offline import, filters, bounded checks for existing pins only | [DiscoverComputers](../mobile/App/DiscoverComputers.swift), [Directory](../mobile/Bridge/Sources/MoonshipLink/Directory.swift) | Missing | — |
| C13 | Open Moonship Bridge or a plain SSH shell, support PTY resize, tabs and shell exit states | [ShellController](../mobile/App/ShellController.swift), [ShellLayout](../mobile/App/ShellLayout.swift), [BridgePipe](../mobile/Bridge/Sources/MoonshipBridge/BridgePipe.swift), [DesktopTool](../mobile/Bridge/Sources/MoonshipBridge/DesktopTool.swift) | Missing | — |
| C14 | List and attach named tmux, Zellij and Herdr sessions, switch windows and create a separate shell | [SessionsView](../mobile/App/SessionsView.swift), [Multiplexer](../mobile/Bridge/Sources/MoonshipBridge/Multiplexer.swift) | Missing | — |
| C15 | Opt into Mosh for plain SSH profiles on a direct UDP path and keep separate file and tunnel channels | [MoshPipe](../mobile/Bridge/Sources/MoonshipBridge/MoshPipe.swift) | Missing | — |

## Recovery, responsiveness and data integrity

| ID | User task and acceptance conditions | iOS source | Android | Evidence or gap |
|---|---|---|---|---|
| R01 | Parse MOONBR01 and bounded multiplexed requests, verify installation and scope terminal IDs to the Keeper, confirm changed Keeper | [Bridge](../mobile/Bridge/Sources/MoonshipBridge/Bridge.swift), [Protocol](../mobile/Bridge/Sources/MoonshipBridge/Protocol.swift), [Computer](../mobile/App/Computer.swift) | Missing | — |
| R02 | Negotiate Direct LZ4 v2, v1 and legacy streams, bound payloads, support separate file and service channels | [TerminalBlock](../mobile/Bridge/Sources/MoonshipLink/TerminalBlock.swift), [DirectStream](../mobile/Bridge/Sources/MoonshipLink/DirectStream.swift) | Partial | [Direct peer and LZ4 tests](bridge/src/main/go/direct_test.go) cover v2, file channels and bad lengths. Older host verification pending. |
| R03 | Fast route race on two saved addresses and SSH fallback, honor Direct-only and SSH-only, stop on identity mismatch | [Routing](../mobile/App/Routing.swift), [Computer](../mobile/App/Computer.swift) | Missing | — |
| R04 | Preserve last full grid while offline, drop disconnected input, warn per pane on uncertain delivery, avoid replay on recovery | [Terminal](../mobile/App/Terminal.swift), [Computer](../mobile/App/Computer.swift), [Bridge](../mobile/Bridge/Sources/MoonshipBridge/Bridge.swift) | Missing | — |
| R05 | Gate foreground input on a fresh probe, distinguish a path change from an outage, keep typing through healthy resizes | [Routing](../mobile/App/Routing.swift), [Terminal](../mobile/App/Terminal.swift) | Missing | — |
| R06 | Bound key and wheel receipts independently, cancel held keys on switch, report slow acknowledgements without blocking other panes | [Terminal](../mobile/App/Terminal.swift), [Bridge](../mobile/Bridge/Sources/MoonshipBridge/Bridge.swift) | Missing | — |
| R07 | Backoff for a visible disconnected workspace, react to network changes, suspend retries in background or constrained conditions | [Computer](../mobile/App/Computer.swift), [Routing](../mobile/App/Routing.swift) | Missing | — |
| R08 | Verify read-only standby on demand, retire while hidden, adopt only after fresh ping, cancel on active route progress | [Standby](../mobile/App/Standby.swift), [PreparedBridge](../mobile/Bridge/Sources/MoonshipBridge/PreparedBridge.swift) | Missing | — |
| R09 | Upgrade idle SSH to Direct after matching identity, fresh ping, list and full screen, preserve active SSH tools | [Routing](../mobile/App/Routing.swift), [PreparedBridge](../mobile/Bridge/Sources/MoonshipBridge/PreparedBridge.swift) | Missing | — |
| R10 | Restore selected terminal and profile only for the same computer and Keeper, coordinate separate Android windows | [Windows](../mobile/App/Windows.swift), [Workspace](../mobile/App/Workspace.swift) | Missing | — |
| R11 | Diagnostics for login, list, first grid, route latency, interruptions and recovery, no terminal text in measurements | [Diagnostics](../mobile/App/Diagnostics.swift) | Missing | — |

## Terminal, panes and gestures

| ID | User task and acceptance conditions | iOS source | Android | Evidence or gap |
|---|---|---|---|---|
| T01 | Render shared Rust VT screens, full snapshots and incremental output, inline images, styled Unicode, box drawing, synchronized output | [Terminal](../mobile/App/Terminal.swift), [GridPainter](../mobile/App/GridPainter.swift), [CellSprites](../mobile/App/CellSprites.swift) | Missing | — |
| T02 | Type Unicode with IME composition and hardware modifiers, arrow and Backspace repeats, distinguish forward delete | [TerminalCanvas](../mobile/App/TerminalCanvas.swift), [Hardware](../mobile/App/Hardware.swift) | Missing | — |
| T03 | Configurable key bar on both sides of fold, reordered keys, arrow speed, retain keyboard across switches, cancel on blur | [KeyBarLayout](../mobile/App/KeyBarLayout.swift), [KeyBarSettings](../mobile/App/KeyBarSettings.swift), [KeyStrip](../mobile/App/KeyStrip.swift) | Missing | — |
| T04 | Pixel scrollback and momentum with bounded paging, timeline, earliest/page/live jumps, OSC 133 prompts, defer resize when reading | [ScrollSurface](../mobile/App/ScrollSurface.swift), [HistoryGlide](../mobile/App/HistoryGlide.swift), [HistoryControls](../mobile/App/HistoryControls.swift) | Missing | — |
| T05 | Bounded program wheel at original cell, animate moving rows, touch to stop, no arrow fallback after mode change | [ProgramScroll](../mobile/App/ProgramScroll.swift) | Missing | — |
| T06 | Search screen and history, next/previous matches, copy mode, selection, clipboard offers and bracketed paste | [CopyMode](../mobile/App/CopyMode.swift), [TerminalSheets](../mobile/App/TerminalSheets.swift) | Missing | — |
| T07 | Resolve OSC 8 and wrapped links by cell including adjacent pages, review location and open locally or on original computer | [LinkPicker](../mobile/App/LinkPicker.swift), [TerminalCanvas](../mobile/App/TerminalCanvas.swift) | Missing | — |
| T08 | Search terminals across computers by folder, exact number, status or agent in English and Turkish, preserve Sidebar order and Helpers | [TerminalList](../mobile/App/TerminalList.swift), [CommandSearch](../mobile/App/CommandSearch.swift) | Missing | — |
| T09 | Create, name, pin, move and split terminals and Helpers, reuse current folder, balance or resize neighboring panes | [TerminalShelf](../mobile/App/TerminalShelf.swift), [PaneKeys](../mobile/App/PaneKeys.swift), [PaneNavigation](../mobile/App/PaneNavigation.swift) | Missing | — |
| T10 | Drag title or Sidebar row onto a pane edge or computer heading, show target and detach a pane into a tab | [PaneDrop](../mobile/App/PaneDrop.swift), [TouchDrag](../mobile/App/TouchDrag.swift) | Missing | — |
| T11 | Pinch to ordered overview, midpoint selects pane or divider, passive snapshots never focus or resize, reverse pinch cancels | [TerminalZoom](../mobile/App/TerminalZoom.swift), [TerminalCard](../mobile/App/TerminalCard.swift), [TerminalMotion](../mobile/App/TerminalMotion.swift), [TerminalMotionSurface](../mobile/App/TerminalMotionSurface.swift) | Missing | — |
| T12 | Swipe to adjacent pane, map and directional feedback, use edges during history or program scroll, cancelled swipe leaves PTY unchanged | [PaneSlide](../mobile/App/PaneSlide.swift), [PaneNavigation](../mobile/App/PaneNavigation.swift) | Missing | — |
| T13 | One pane on narrow windows, tree or dense rows on wide screens, up to twelve live attachments, fold and IME aware sizing | [Division](../mobile/App/Division.swift), [PaneRows](../mobile/App/PaneRows.swift), [PaneFrames](../mobile/App/PaneFrames.swift), [MainArea](../mobile/App/MainArea.swift) | Missing | — |
| T14 | Full screen pane with draggable return control, zoom a pane and restore its split | [PaneFullScreen](../mobile/App/PaneFullScreen.swift), [FloatingControls](../mobile/App/FloatingControls.swift) | Missing | — |
| T15 | Floating terminal preview, drag to corner, minimize, swap with active pane, no input or resize on preview | [FloatingPane](../mobile/App/FloatingPane.swift), [FloatingOverlay](../mobile/App/FloatingOverlay.swift) | Missing | — |
| T16 | Explicit close target including Helpers, close now or undo within 8 seconds, 20 with accessibility, invalidate on reconnect | [DeferredClose](../mobile/App/DeferredClose.swift) | Missing | — |
| T17 | Commands, global and pane shortcuts, terminal and action search with accessible large text and keyboard navigation | [CommandField](../mobile/App/CommandField.swift), [CommandSearch](../mobile/App/CommandSearch.swift), [Navigation](../mobile/App/Navigation.swift) | Missing | — |
| T18 | Create and review shortcuts, opt into hardware-only direct execution, conflict checks and target validation | [Shortcuts](../mobile/App/Shortcuts.swift), [ShortcutReview](../mobile/App/ShortcutReview.swift) | Missing | — |
| T19 | Configurable drawn shortcuts with guide, custom actions and review when needed | [GestureBinding](../mobile/App/GestureBinding.swift), [GestureViews](../mobile/App/GestureViews.swift) | Missing | — |

## Drafts and agents

| ID | User task and acceptance conditions | iOS source | Android | Evidence or gap |
|---|---|---|---|---|
| A01 | Compose multiline text, insert or send deliberately, preserve draft and destination across rotation, keyboard changes and switching panes | [CommandField](../mobile/App/CommandField.swift), [TerminalSheets](../mobile/App/TerminalSheets.swift) | Missing | — |
| A02 | Encrypted device-local draft recovery, seven-day expiry, review before reusing, clear drafts, preserve file edit conflicts | [DraftArchive](../mobile/App/DraftArchive.swift), [DraftRecovery](../mobile/App/DraftRecovery.swift), [FileDraft](../mobile/App/FileDraft.swift) | Missing | — |
| A03 | On-device dictation with explicit microphone permission, review transcript before sending, typed fallback | [Dictation](../mobile/App/Dictation.swift), [Transcription](../mobile/App/Transcription.swift) | Missing | — |
| A04 | Attach selected text, screen, image or document, review target and quote uploaded path, no automatic Return | [Attachments](../mobile/App/Attachments.swift), [StagedDocument](../mobile/App/StagedDocument.swift) | Missing | — |
| A05 | Activity and Attention across computers, filter requests, distinguish reported status, jump to next waiting agent | [Activity](../mobile/App/Activity.swift), [Fleet](../mobile/App/Fleet.swift) | Missing | — |
| A06 | Choose installed agent, model and permissions, Ask or Task, new or existing Helper, delivery receipts and cancellation | [Agents](../mobile/App/Agents.swift), [AgentOptions](../mobile/App/AgentOptions.swift) | Missing | — |
| A07 | Follow up, clarify, pause or resume, stop, collect receipts, keep uncertainty visible with no automatic duplicate request | [Agents](../mobile/App/Agents.swift), [ConversationTools](../mobile/App/ConversationTools.swift) | Missing | — |
| A08 | Formatted replies, tables, transcript search and jump, select a quotation and add comments to an unsent draft | [AnswerBlocks](../mobile/App/AnswerBlocks.swift), [AnswerTable](../mobile/App/AnswerTable.swift), [ConversationTools](../mobile/App/ConversationTools.swift) | Missing | — |
| A09 | Review setup for Claude Code, Codex, OpenCode and Pi, rerun dry run before confirmation, never force | [AgentSetupView](../mobile/App/AgentSetupView.swift), [AgentSetup](../mobile/Bridge/Sources/MoonshipBridge/AgentSetup.swift), [AgentFiles](../mobile/Bridge/Sources/MoonshipBridge/AgentFiles.swift) | Missing | — |
| A10 | Explicitly read recent chats from four providers over SSH, follow for five minutes, clear on switch or background | [SavedChats](../mobile/App/SavedChats.swift), [SavedConversation](../mobile/Bridge/Sources/MoonshipBridge/SavedConversation.swift), [ConversationReader](../mobile/Bridge/Sources/MoonshipBridge/ConversationReader.swift), [OpenCodeReader](../mobile/Bridge/Sources/MoonshipBridge/OpenCodeReader.swift) | Missing | — |
| A11 | Verify selected chat again before resuming by ID in a new terminal or opening an existing one | [SavedChats](../mobile/App/SavedChats.swift), [SavedConversation](../mobile/Bridge/Sources/MoonshipBridge/SavedConversation.swift) | Missing | — |
| A12 | Opt-in usage counters for Codex or Claude, interactive chart, sample totals and Codex quota windows, clear on departure | [UsageView](../mobile/App/UsageView.swift), [AgentUsage](../mobile/Bridge/Sources/MoonshipBridge/AgentUsage.swift) | Missing | — |

## Files, projects and review

| ID | User task and acceptance conditions | iOS source | Android | Evidence or gap |
|---|---|---|---|---|
| F01 | Browse home or terminal folder, navigate up, hidden items, search, copy folder or shell-quoted path, create folder and text file | [FilesView](../mobile/App/FilesView.swift), [Files](../mobile/Bridge/Sources/MoonshipBridge/Files.swift), [FileSession](../mobile/Bridge/Sources/MoonshipBridge/FileSession.swift) | Missing | — |
| F02 | Preview and share, export to Android document provider, verified SFTP over SSH or Direct, bounded file reads | [FilesView](../mobile/App/FilesView.swift), [FileReadWindow](../mobile/Bridge/Sources/MoonshipBridge/FileReadWindow.swift) | Missing | — |
| F03 | Upload single or dragged files to reviewed folder or private location, progress, cancellation, exclusive creation and pipelining | [FileTransfer](../mobile/App/FileTransfer.swift), [FileUpload](../mobile/Bridge/Sources/MoonshipBridge/FileUpload.swift), [StagedDocument](../mobile/App/StagedDocument.swift) | Missing | — |
| F04 | Edit UTF-8, search, undo and redo, save a copy, reread original bytes and mode before atomic rename, handle conflicts | [FileEditor](../mobile/App/FileEditor.swift), [FileDraft](../mobile/App/FileDraft.swift), [RemoteRevision](../mobile/Bridge/Sources/MoonshipBridge/RemoteRevision.swift) | Missing | — |
| F05 | Locate repository, browse branches and folders, workspaces and sessions, switch by computer and folder, choose terminal or agent | [WorkspacesView](../mobile/App/WorkspacesView.swift), [Workspace](../mobile/App/Workspace.swift), [Repository](../mobile/Bridge/Sources/MoonshipBridge/Repository.swift), [Workspaces](../mobile/Bridge/Sources/MoonshipBridge/Workspaces.swift) | Missing | — |
| F06 | Create isolated Git worktree from pinned start revision, verify target, handle stale branch or interrupted creation without replay | [WorkspacesView](../mobile/App/WorkspacesView.swift), [Workspaces](../mobile/Bridge/Sources/MoonshipBridge/Workspaces.swift) | Missing | — |
| F07 | Separate staged and unstaged Git files, patch headers, binary changes, search and line navigation, confirm exact staged or unstaged patch | [ChangesView](../mobile/App/ChangesView.swift), [ReviewPatch](../mobile/App/ReviewPatch.swift), [GitReview](../mobile/Bridge/Sources/MoonshipBridge/GitReview.swift) | Missing | — |
| F08 | Ask about a line or hunk, preserve range excerpts across files, edit/remove/undo notes, transfer to unsent draft for the original target | [ReviewNotes](../mobile/App/ReviewNotes.swift), [ChangesView](../mobile/App/ChangesView.swift) | Missing | — |
| F09 | Browse commit history, author search, compare branches and pin revisions, handle rename, root and moved refs, return to local edits | [ChangeHistory](../mobile/App/ChangeHistory.swift), [GitReview](../mobile/Bridge/Sources/MoonshipBridge/GitReview.swift) | Missing | — |

## Web apps, previews and browser tools

| ID | User task and acceptance conditions | iOS source | Android | Evidence or gap |
|---|---|---|---|---|
| B01 | List recognized development listeners on request over SSH or Direct, filter by account and port, never scan addresses | [ProjectStart](../mobile/App/ProjectStart.swift), [DevelopmentServers](../mobile/App/DevelopmentServers.swift), [DevelopmentServer](../mobile/Bridge/Sources/MoonshipLink/DevelopmentServer.swift) | Missing | — |
| B02 | Confirm HTTP or HTTPS, localhost, account and port before tunneling, support independent paired previews with terminal stopped | [PrivatePreview](../mobile/App/PrivatePreview.swift), [PreviewPorts](../mobile/App/PreviewPorts.swift), [ServiceAccess](../mobile/App/ServiceAccess.swift) | Missing | — |
| B03 | Create or remove SSH forwards, filter by local or remote port, close only confirmed items, distinguish preview tabs | [PortForward](../mobile/Bridge/Sources/MoonshipBridge/PortForward.swift), [PreviewPorts](../mobile/App/PreviewPorts.swift) | Missing | — |
| B04 | Reserve loopback port for two minutes across verified reconnect, never replay a started request, preserve independent forwarding channels | [PortForward](../mobile/Bridge/Sources/MoonshipBridge/PortForward.swift), [Routing](../mobile/App/Routing.swift) | Missing | — |
| B05 | In-app Android WebView, edit address, load recent terminal links, navigate, find, zoom, full screen with movable controls | [Browser](../mobile/App/Browser.swift), [BrowserView](../mobile/App/BrowserView.swift), [BrowserRow](../mobile/App/BrowserRow.swift) | Missing | — |
| B06 | New, duplicate, reorder, reopen, save, restore and close grouped tabs and bookmarks per computer, hardware shortcuts | [Browser](../mobile/App/Browser.swift), [BrowserKeys](../mobile/App/BrowserKeys.swift), [TabGroups](../mobile/App/TabGroups.swift) | Missing | — |
| B07 | Explicit page inspection, element pick, review report and send feedback through a draft | [Inspection](../mobile/App/Inspection.swift), [PageReport](../mobile/App/PageReport.swift) | Missing | — |
| B08 | Capture and mark up images, draw, numbered pins, opaque cover, undo, redo and notes, resume editing and review upload snapshot | [Markup](../mobile/App/Markup.swift), [Attachments](../mobile/App/Attachments.swift) | Missing | — |
| B09 | Record and review silent page video, stop or retake, share or upload only after confirming destination | [PageMovie](../mobile/App/PageMovie.swift), [PageRecorder](../mobile/App/PageRecorder.swift) | Missing | — |
| B10 | View existing desktop Chromium tabs through the temporary Helper on SSH, verify ownership and close Helper on departure | [DesktopTabsView](../mobile/App/DesktopTabsView.swift), [DesktopBrowser](../mobile/Bridge/Sources/MoonshipBridge/DesktopBrowser.swift), [ChromiumTools](../mobile/Bridge/Sources/MoonshipBridge/ChromiumTools.swift) | Missing | — |
| B11 | Desktop tab capture, zoom, history, scroll, viewport, reload, reveal, DevTools and recording on the computer | [DesktopPreview](../mobile/App/DesktopPreview.swift), [DesktopTabsView](../mobile/App/DesktopTabsView.swift) | Missing | — |
| B12 | Inspect desktop elements, review click, hover, fill and select, revalidate the live target before acting and never replay | [DesktopReportView](../mobile/App/DesktopReportView.swift), [DesktopBrowser](../mobile/Bridge/Sources/MoonshipBridge/DesktopBrowser.swift) | Missing | — |

## Simulators, screens and remote desktop

| ID | User task and acceptance conditions | iOS source | Android | Evidence or gap |
|---|---|---|---|---|
| S01 | Discover booted Apple simulators through SSH, refresh stills or live preview, pick a panel, zoom and mark up | [Simulation](../mobile/App/Simulation.swift), [SimulatorView](../mobile/App/SimulatorView.swift), [SimulatorFixture](../mobile/App/SimulatorFixture.swift), [Simulator](../mobile/Bridge/Sources/MoonshipBridge/Simulator.swift) | Missing | — |
| S02 | Explicit simulator control, tap, hold, drag, pinch, rotate and change Duo posture with devicehubctl | [SimulatorInput](../mobile/App/SimulatorInput.swift), [SimulatorAction](../mobile/Bridge/Sources/MoonshipBridge/SimulatorAction.swift) | Missing | — |
| S03 | Discover only Android emulators on request, confirm device and orientation for tap, hold, swipe, rotate, Home and Back | [SimulatorView](../mobile/App/SimulatorView.swift), [AndroidEmulator](../mobile/Bridge/Sources/MoonshipBridge/AndroidEmulator.swift) | Missing | — |
| S04 | Standalone desktop profiles, separate credentials, explicit identity review and revocation, opt-in clipboard, view-only default | [DesktopLibrary](../mobile/App/DesktopLibrary.swift), [RemoteDesktop](../mobile/App/RemoteDesktop.swift), [TrustedScreens](../mobile/App/TrustedScreens.swift) | Missing | — |
| S05 | Screen Sharing on a Mac with OpenScreens-equivalent login, standard, full quality and high-performance modes | [RemoteDesktop](../mobile/App/RemoteDesktop.swift) | Missing | — |
| S06 | Independent VNC and RDP sessions, keyboard and pointer, trackpad on folded screen, transport identity and encryption warnings | [RemoteDesktop](../mobile/App/RemoteDesktop.swift), [TrustedScreens](../mobile/App/TrustedScreens.swift) | Missing | — |
| S07 | Discover Direct displays and individual windows independent of a terminal, distinguish browser and simulator sources | [LiveScreens](../mobile/App/LiveScreens.swift), [Video](../mobile/Bridge/Sources/MoonshipLink/Video.swift) | Missing | — |
| S08 | Hardware H.264 decode with Android MediaCodec, adaptive, high detail and low data options, idle receipts, frame and draw statistics | [LivePlayback](../mobile/App/LivePlayback.swift), [LiveCanvas](../mobile/App/LiveCanvas.swift), [Decoder](../mobile/Bridge/Sources/MoonshipLink/Decoder.swift), [VideoReader](../mobile/Bridge/Sources/MoonshipLink/VideoReader.swift) | Missing | — |
| S09 | Recover visible stream independently after loss, retain viewer identity, enter view-only until fresh image and explicit control | [LiveViewer](../mobile/App/LiveViewer.swift), [LivePlayback](../mobile/App/LivePlayback.swift) | Missing | — |
| S10 | Take and stop control, pointer, trackpad, scroll, center, keyboard, direct touch, fold placement, zoom, fit/fill and movable controls | [LiveDeck](../mobile/App/LiveDeck.swift), [LivePointer](../mobile/App/LivePointer.swift), [LiveTrackpad](../mobile/App/LiveTrackpad.swift), [LiveViewer](../mobile/App/LiveViewer.swift) | Missing | — |

## Android integration and accessibility

| ID | User task and acceptance conditions | iOS source | Android | Evidence or gap |
|---|---|---|---|---|
| P01 | System, Light, Dark, OLED and imported Ghostty or iTerm themes, terminal font, size, line height, cursor, bold and contrast | [Appearance](../mobile/App/Appearance.swift), [PreferencesView](../mobile/App/PreferencesView.swift), [MoonMark](../mobile/Shared/MoonMark.swift) | Missing | — |
| P02 | Searchable settings sections, acknowledgements, English and Turkish including errors and accessibility labels | [PreferencesView](../mobile/App/PreferencesView.swift) | Missing | — |
| P03 | TalkBack, larger text, hardware navigation, gesture alternatives, motion settings, narrow screens, fold transitions, window resize | [MainArea](../mobile/App/MainArea.swift), [TerminalCanvas](../mobile/App/TerminalCanvas.swift), [MoonshipApp](../mobile/App/MoonshipApp.swift) | Missing | — |
| P04 | App lock, hide sensitive previews, Android Keystore device-only storage and backup exclusion, no external telemetry | [Fleet](../mobile/App/Fleet.swift), [Profiles](../mobile/App/Profiles.swift), [MoonshipApp](../mobile/App/MoonshipApp.swift) | Partial | Backup excluded in the [manifest](app/src/main/AndroidManifest.xml), runtime checks pending |
| P05 | Agent alerts, opt-in OS notifications and count-only ongoing activity with freshness expiry, no push relay | [Activity](../mobile/App/Activity.swift), [ActivityWidget](../mobile/Live/ActivityWidget.swift), [FleetActivity](../mobile/Shared/FleetActivity.swift), [SmallActivity](../mobile/Shared/SmallActivity.swift) | Missing | — |
| P06 | Android home and lock screen widgets where supported, launcher actions, Quick Settings and navigation intents for Terminals, Activity and Commands, honor lock | [Siri](../mobile/App/Siri.swift), [ShortcutWidget](../mobile/Live/ShortcutWidget.swift), [ShortcutPanel](../mobile/Shared/ShortcutPanel.swift), [OpenScreen](../mobile/Shared/OpenScreen.swift) | Missing | — |
| P07 | Wear OS companion, opt-in paired summary requests only while phone is unlocked and foreground, confirm replies, no shell or keys | [PhoneWatch](../mobile/App/PhoneWatch.swift), [WatchMessage](../mobile/Shared/WatchMessage.swift), [MoonshipWatch](../mobile/Watch/MoonshipWatch.swift), [WatchClient](../mobile/Watch/WatchClient.swift) | Missing | — |
| P08 | Background/foreground, offline continuity, process recreation, stop controls and sensitive readers on departure, separate host retention from app lifetime | [Fleet](../mobile/App/Fleet.swift), [Computer](../mobile/App/Computer.swift), [MoonshipApp](../mobile/App/MoonshipApp.swift) | Missing | — |
