import MoonshipBridge
import SwiftUI

/// The Terminal's foot: one row of one height, whatever stands in it, so the
/// screen above does not move. The keys; the history's row while it is read;
/// what is done with marked words; or the field a longer command is written
/// in. Over it, only while something is in the way, one line says so with its
/// one way on.
struct InputBar: View {
    let host: Computer
    let terminal: Terminal
    /// The Chat/Terminal switch leads the row, where no column holds it.
    let circle: Bool
    /// The keyboard's key stands in the row, not in the column of a Duo's cover.
    let keyboardKey: Bool
    /// How tall the page is that this is the foot of.
    let height: CGFloat
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.scenePhase) private var phase
    @Environment(Fleet.self) private var fleet
    /// Nothing could be typed for a moment. Most of what is in the way passes
    /// before anyone could read of it.
    @State private var late = false
    /// How many characters of a pasted command do not show.
    @State private var hidden = 0
    @State private var upload = LineUpload()

    var body: some View {
        VStack(spacing: Measure.gap) {
            if sleeps || terminal.inputRejected || terminal.needsScreenRefresh || late && terminal.saysWait
                || hidden > 0 || wants != nil
            {
                plane.modifier(BesideHinge())
            }
            if terminal.composing {
                ComposeRow(terminal: terminal).modifier(BesideHinge())
            } else if terminal.holdsKeys {
                row
            } else if circle {
                FormCircle(host: host, terminal: terminal).frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .modifier(LineUploadQuestions(upload: upload, host: host, terminal: terminal))
        .recoversDraft(.command, of: terminal)
        // Nobody waits while the app is away. Said to whoever comes back, the line
        // would take rows from the Terminal for the moment until it is there again.
        // One that stood there before stays.
        .task(id: [terminal.canType, phase == .background]) {
            if terminal.canType { late = false }
            guard !terminal.canType, !late, phase != .background else { return }
            try? await Task.sleep(for: .milliseconds(450))
            if !Task.isCancelled { late = true }
        }
        .task(id: terminal.composing ? terminal.draft : "") {
            let words = terminal.composing ? terminal.draft : ""
            // A long paste is looked through beside the typing, not in it.
            let found = await Task.detached { HiddenCharacters.count(in: words) }.value
            if !Task.isCancelled, hidden != found { hidden = found }
        }
    }

    private var row: some View {
        HStack(spacing: Measure.gap) {
            if circle { FormCircle(host: host, terminal: terminal) }
            if terminal.selection != nil {
                SelectionRow(terminal: terminal).modifier(BesideHinge())
                hide
            } else if let position = terminal.historyPosition, terminal.canType {
                HistoryControls(terminal: terminal, position: position).id(ObjectIdentifier(terminal))
                hide
            } else {
                KeyStrip(
                    host: host, terminal: terminal, session: terminal.keyBarSession, upload: upload,
                    keyboardKey: keyboardKey, resting: late && !terminal.canType)
            }
        }
        .frame(height: Measure.target)
    }

    /// The keyboard can be put away from every row, not only from the keys'.
    @ViewBuilder private var hide: some View {
        if terminal.keyboard && keyboardKey {
            GlassCircle("Hide Keyboard", systemImage: "keyboard.chevron.compact.down") { terminal.toggleKeyboard() }
                .accessibilityIdentifier("keyboard")
        }
    }

    // MARK: The line

    /// That its agent sleeps does not pass by itself, and is said at once;
    /// where its computer is away that comes first.
    private var sleeps: Bool { terminal.asleep && host.online && terminal.pendingOpen == nil }

    /// What its agent wants that stands in its chat alone: the Terminal's own screen says nothing of it.
    private var wants: String? {
        guard host.online, terminal.talkSwitch == .chat || terminal.chatForm == "terminal" else { return nil }
        return terminal.facts.wantsLine
    }

    /// The line over the row. In the largest type it may be taller than the
    /// Terminal has room for: it scrolls then, with the row in sight under it.
    @ViewBuilder private var plane: some View {
        if size.isAccessibilitySize {
            AtMost(height: max(Measure.line, height - 150)) {
                ScrollView { line }.scrollBounceBehavior(.basedOnSize)
            }
            .clipShape(.rect(cornerRadius: Measure.corner))
        } else {
            line
        }
    }

    /// The most pressing first: that nobody is there who takes words, those
    /// that did not get through, the connection, what the screen waits for,
    /// what a paste hides.
    @ViewBuilder private var line: some View {
        if sleeps {
            SleepLine(host: host, terminal: terminal)
        } else if let issue = terminal.inputIssue {
            rejected(issue)
        } else if terminal.pendingOpen != nil {
            NetLine(.dialing, text: Text("Opening workspace"))
        } else if !host.online {
            ConnectionLine(host: host, id: "terminal-connection")
        } else if host.checking && !terminal.canType {
            NetLine(.dialing, text: Text("Checking connection"))
        } else if terminal.needsScreenRefresh {
            refresh(.failed, Text("Terminal isn’t updating"))
        } else if !terminal.canType {
            refresh(.dialing, Text("Updating Terminal"))
        } else if hidden == 0, let wants {
            NetLine(
                .needsYou, text: Text(verbatim: wants), textID: "terminal-wants", actionTitle: Text("Show as Chat"),
                actionID: "terminal-wants-chat"
            ) {
                FormSwitch(host: host, terminal: terminal)?.press(host, terminal, fleet: fleet)
            }
        } else {
            NetLine(
                .failed, text: hidden == 1 ? Text("1 hidden character") : Text("\(hidden) hidden characters"),
                textID: "compose-hidden", actionTitle: Text("Remove"), actionID: "compose-hidden-remove"
            ) {
                terminal.draft = HiddenCharacters.removed(from: terminal.draft)
            }
        }
    }

    private func refresh(_ state: NetLine.State, _ text: Text) -> some View {
        NetLine(
            state, text: text, actionTitle: terminal.raw ? nil : Text("Refresh"), actionID: "refresh-terminal-screen",
            action: terminal.refreshScreen)
    }

    /// Typed words that did not get through. The way on is to type again, or
    /// first whatever brings the program back.
    @ViewBuilder private func rejected(_ issue: Terminal.InputIssue) -> some View {
        let text =
            issue == .unconfirmed
            ? Text("Check the last line").accessibilityLabel(Text("Input may have arrived. Check the Terminal."))
            : Text("Input wasn’t sent")
        if terminal.inputReady {
            NetLine(
                .failed, text: text, textID: "input-status", actionTitle: Text("Keep Typing"),
                actionID: "resume-typing", action: terminal.resumeTyping)
        } else if host.online {
            NetLine(
                .failed, text: text, textID: "input-status",
                actionTitle: terminal.needsScreenRefresh ? Text("Refresh") : nil,
                actionID: "refresh-terminal-screen", action: terminal.refreshScreen)
        } else {
            ConnectionLine(host: host, id: "terminal-connection", rejected: text)
        }
    }
}

extension Terminal {
    /// Worth a line when nothing can be typed. A tab's first screen is on its
    /// way without one.
    fileprivate var saysWait: Bool { !canType && (keepsControls || host?.online == false) }
}

/// What the keys' row shows of the history and of marked words, and that the
/// agent sleeps, over the work itself where no foot stands: in full screen,
/// while Find is open, over a program that has ended, in a pane beside the one
/// in front. The screen under it keeps its size.
struct WorkControls: View {
    let terminal: Terminal
    /// The pane fills the screen, with its way out in the corner.
    let full: Bool

    var body: some View {
        Group {
            if terminal.selection != nil {
                if !terminal.hasFoot { row { SelectionRow(terminal: terminal) } }
            } else if let position = terminal.historyPosition {
                if !terminal.hasFoot, full, terminal.canType, !terminal.isFinding {
                    row { HistoryControls(terminal: terminal, position: position, over: true) }
                } else if !terminal.hasFoot || terminal.composing || !terminal.canType {
                    row {
                        GlassCircle("Live Output", systemImage: "arrow.down") { terminal.bottom() }
                            .accessibilityIdentifier("live-output")
                            .frame(maxWidth: .infinity, alignment: .trailing)
                    }
                }
            } else if terminal.asleep, !terminal.hasFoot, let host = terminal.host, host.online {
                row { SleepLine(host: host, terminal: terminal) }
            } else if let room = terminal.textGoesOn, terminal.canType, !terminal.asleep {
                // Beside the words with which the program says so, over its field.
                GlassCircle("Jump to Latest", systemImage: "arrow.down") { terminal.toEndOfText() }
                    .accessibilityIdentifier("terminal-to-end")
                    .frame(maxWidth: .infinity, alignment: .trailing)
                    .padding(.trailing, Measure.gap)
                    // And over the way out of full screen and the keyboard's key.
                    .padding(
                        .bottom,
                        max(room, full ? ExitTerminalFullScreen.room.height + 2 * (Measure.target + Measure.gap) : 0))
                    .transition(.opacity)
            }
        }
        .frame(maxHeight: .infinity, alignment: .bottom)
        .animation(.snappy(duration: 0.2), value: terminal.textGoesOn != nil)
    }

    private func row(@ViewBuilder _ content: () -> some View) -> some View {
        let exit = ExitTerminalFullScreen.room
        return content()
            .padding(.leading, full ? exit.width : Measure.gap)
            // Level with the way out, and beside it.
            .padding(.trailing, full ? exit.width + Measure.target + Measure.gap : Measure.gap)
            .padding(.bottom, full ? exit.height : Measure.gap)
    }
}

/// What the connection to a computer says over the foot of its work, with its
/// one way on: "Studio is not connected" with Connect, "Sign-in needed" with Sign In.
struct ConnectionLine: View {
    let host: Computer
    /// What the tests find the way on by.
    let id: String
    /// Typed words that did not get through, said instead of the connection's own.
    var rejected: Text?
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let line = NetLine(host, name: fleet.computerName(host), id: id) { fleet.connect(host) }
        if let rejected {
            NetLine(
                .failed, text: rejected, textID: "input-status", actionTitle: line.actionTitle, actionID: id,
                action: line.action)
        } else {
            line
        }
    }
}

/// Keeps what cannot be divided on the longer side of a fold.
private struct BesideHinge: ViewModifier {
    @State private var hinge: DisplayDivision?

    private var first: Bool { hinge.map { $0.firstEnd >= $0.length(first: false) } ?? true }

    func body(content: Content) -> some View {
        content
            .padding(.leading, first ? 0 : hinge?.secondStart ?? 0)
            .padding(.trailing, first ? hinge.map { $0.total - $0.firstEnd } ?? 0 : 0)
            .background {
                GeometryReader { proxy in
                    let found = DisplayDivision.active(in: proxy, minimum: CGSize(width: 100, height: 100))
                    Color.clear.onChange(of: found?.horizontal == true ? found : nil, initial: true) { _, now in
                        hinge = now
                    }
                }
            }
    }
}
