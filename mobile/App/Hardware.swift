import MoonshipBridge
import SwiftUI

extension Computer {
    func selectFromKeyboard(_ id: TerminalID) {
        guard let terminal = terminals[id] else { return }
        guard selected != id else {
            terminal.pendingOpen = nil
            return
        }
        let keepKeyboard = selectedTerminal?.keyboard == true
        select(id)
        if keepKeyboard { selectedTerminal?.keyboard = true }
    }

    func cycle(_ delta: Int, inSplit: Bool = false) {
        guard let selected else { return }
        let order = inSplit ? layout.rows.first(where: { $0.ids.contains(selected) })?.ids ?? [] : layout.ordered
        guard order.count > 1, let index = order.firstIndex(of: selected) else { return }
        selectFromKeyboard(order[(index + delta % order.count + order.count) % order.count])
    }

    func shiftRow(_ delta: Int) {
        guard canInteract, let selected, let index = layout.rows.firstIndex(where: { $0.ids.contains(selected) }) else {
            return
        }
        let destination = max(0, min(layout.rows.count - 1, index + delta))
        if destination != index { perform(.move(selected, UInt32(destination + 1))) }
    }
}

/// All bindings are scoped to one window. Build the set again at invocation
/// so a command captured before a sheet or lock can't target a stale pane.
struct WorkspaceKey {
    let title, input: String
    let flags: UIKeyModifierFlags
    let action: @MainActor () -> Void

    var shortcut: String {
        let label =
            switch input {
            case UIKeyCommand.inputLeftArrow: "←"
            case UIKeyCommand.inputRightArrow: "→"
            case UIKeyCommand.inputUpArrow: "↑"
            case UIKeyCommand.inputDownArrow: "↓"
            case "\t": "⇥"
            case "\r": "↩"
            default: input.uppercased()
            }
        return (flags.contains(.control) ? "⌃" : "") + (flags.contains(.alternate) ? "⌥" : "")
            + (flags.contains(.shift) ? "⇧" : "") + (flags.contains(.command) ? "⌘" : "") + label
    }
}

extension Fleet {
    func workspaceKeys(forPalette: Bool = false) -> [WorkspaceKey] {
        guard !locked, started, notice == nil, current?.notice == nil,
            panel == nil || forPalette
        else { return [] }
        var keys = [WorkspaceKey]()
        func bind(
            _ title: String, _ input: String, _ flags: UIKeyModifierFlags = .command,
            _ action: @escaping @MainActor () -> Void
        ) {
            keys.append(WorkspaceKey(title: title, input: input, flags: flags, action: action))
        }
        if pendingClose != nil {
            bind(String(localized: "Undo close"), "t", [.command, .shift]) { self.cancelClose() }
        }
        if !forPalette {
            bind(String(localized: "Command palette"), "p", [.command, .shift]) { self.panel = .commands }
        }
        bind(String(localized: "All terminals"), "p") { self.panel = .overview }
        bind(String(localized: "Activity"), "a", [.command, .shift]) { self.panel = .activity }
        bind(String(localized: "Agent Inbox"), "i", [.alternate, .command]) { self.panel = .agentInbox }
        bind(String(localized: "Next waiting agent"), "j", [.command, .shift]) { self.nextWaitingAgent() }
        bind(String(localized: "Settings"), ",") { self.panel = .settings }
        bind(String(localized: "Computers"), "k", [.command, .shift]) { self.panel = .connections }
        bind(String(localized: "Remote desktop"), "r", [.command, .shift]) { self.panel = .desktop(self.current?.id) }
        guard let host = current else { return keys }
        let order = host.layout.ordered
        if host.selectedTerminal != nil {
            bind(String(localized: "Floating terminal"), "m", [.command, .shift]) { self.panel = .floating(host.id) }
        }
        if !forPalette {
            for (index, id) in order.prefix(8).enumerated() {
                bind(String(localized: "Terminal \(index + 1)"), String(index + 1)) { host.selectFromKeyboard(id) }
            }
            if let last = order.last {
                bind(String(localized: "Last terminal"), "9") { host.selectFromKeyboard(last) }
            }
        }
        bind(String(localized: "Toggle sidebar"), "s", [.command, .control]) {
            if self.expanded {
                self.visibility = self.visibility == .detailOnly ? .all : .detailOnly
            } else {
                self.compactColumn = self.compactColumn == .detail ? .sidebar : .detail
            }
        }
        bind(String(localized: "Next terminal"), "]", [.command, .shift]) { host.cycle(1) }
        bind(String(localized: "Previous terminal"), "[", [.command, .shift]) { host.cycle(-1) }
        bind(String(localized: "Next pane"), "]", [.command, .alternate]) { host.cycle(1, inSplit: true) }
        bind(String(localized: "Previous pane"), "[", [.command, .alternate]) { host.cycle(-1, inSplit: true) }
        if host.canInteract {
            bind(String(localized: "Move tab forward"), UIKeyCommand.inputRightArrow, [.command, .alternate, .shift]) {
                host.shiftRow(1)
            }
            bind(String(localized: "Move tab backward"), UIKeyCommand.inputLeftArrow, [.command, .alternate, .shift]) {
                host.shiftRow(-1)
            }
            bind(String(localized: "New terminal"), "t") {
                self.newTerminal(on: host)
            }
        }
        guard let terminal = host.selectedTerminal else { return keys }
        if let document = host.activeDocument {
            bind(String(localized: "Close file"), "w") { host.closeDocument(document, in: terminal) }
            bind(String(localized: "Open file"), "o", [.command, .shift]) {
                self.panel = .project(host.id, terminal.id)
            }
            return keys
        }
        bind(String(localized: "Close terminal"), "w") { self.panel = .close(host.id, terminal.id) }
        if !terminal.showingChat {
            bind(String(localized: "Compose"), "e", [.command, .shift]) { self.panel = .compose(host.id, terminal.id) }
        }
        bind(String(localized: "Browser"), "b", [.command, .shift]) {
            if host.browser.dockedTo == terminal.id {
                host.browser.dockedTo = nil
            } else {
                self.panel = .browser(host.id)
            }
        }
        bind(String(localized: "Focus browser"), "b", [.command, .alternate]) {
            terminal.keyboard = false
            self.panel = .browser(host.id)
        }
        bind(String(localized: "Files"), "o") { self.panel = .files(host.id, terminal.id) }
        if !terminal.raw {
            bind(String(localized: "Open file"), "o", [.command, .shift]) {
                self.panel = .project(host.id, terminal.id)
            }
            bind(String(localized: "Workspaces"), "j", [.command, .alternate]) {
                self.panel = .workspaces(host.id, terminal.id)
            }
        }
        bind(String(localized: "Changes"), "g", [.command, .shift]) { self.panel = .changes(host.id, terminal.id) }
        if terminal.raw {
            bind(String(localized: "Sessions and tabs"), "j") { self.panel = .sessions(host.id, nil, nil) }
        } else {
            bind(String(localized: "Agents"), "j") { self.panel = .agents(host.id, terminal.id) }
        }
        if !terminal.showingChat && (!terminal.raw || terminal.visible != nil) {
            bind(String(localized: "Find"), "f") {
                if terminal.isFinding { terminal.endFind() } else { terminal.isFinding = true }
            }
            bind(String(localized: "Earliest output"), UIKeyCommand.inputUpArrow) { terminal.earliestOutput() }
            bind(String(localized: "Live output"), UIKeyCommand.inputDownArrow) { terminal.bottom() }
            bind(String(localized: "Previous prompt"), UIKeyCommand.inputUpArrow, [.command, .alternate, .shift]) {
                terminal.jumpPrompt(forward: false)
            }
            bind(String(localized: "Next prompt"), UIKeyCommand.inputDownArrow, [.command, .alternate, .shift]) {
                terminal.jumpPrompt(forward: true)
            }
            bind(String(localized: "Previous page"), UIKeyCommand.inputUpArrow, [.command, .shift]) {
                terminal.historyPage(forward: false)
            }
            bind(String(localized: "Next page"), UIKeyCommand.inputDownArrow, [.command, .shift]) {
                terminal.historyPage(forward: true)
            }
            bind(String(localized: "Copy mode"), "c", [.command, .shift]) {
                self.panel = .copyMode(host.id, terminal.id)
            }
        }
        if let navigation = host.navigation {
            // UIKit may keep the first responder's list through a pane
            // handoff. Register both directions together. The palette
            // lists only real neighbors and navigate checks again on use.
            for side in Side.allCases where !forPalette || navigation.neighbor(terminal.id, toward: side) != nil {
                bind(side.focusLabel, side.keyInput, [.command, .alternate]) { host.navigate(side, moving: false) }
                if host.canInteract {
                    bind(side.moveLabel, side.keyInput, [.command, .alternate, .control]) {
                        host.navigate(side, moving: true)
                    }
                }
            }
        }
        if host.canInteract {
            func split(_ side: Side) {
                if terminal.raw {
                    self.panel = .sessions(host.id, terminal.id, side)
                } else {
                    self.split(terminal, on: host, toward: side)
                }
            }
            bind(String(localized: "Split right"), "d") { split(.right) }
            bind(String(localized: "Split down"), "d", [.command, .shift]) { split(.down) }
            bind(String(localized: "Split left"), "d", [.command, .alternate]) { split(.left) }
            bind(String(localized: "Split up"), "d", [.command, .alternate, .shift]) { split(.up) }
            bind(String(localized: "Split to fit"), "d", [.command, .control]) {
                let size = terminal.paneFrame?.size ?? .zero
                split(size.width >= max(340, 1.25 * size.height) ? .right : .down)
            }
            if !host.fixedDivision {
                for side in Side.allCases {
                    bind(side.resizeTitle, side.keyInput, [.command, .control]) { host.adjustDivider(side) }
                }
                bind(String(localized: "Balance"), "=", [.command, .control]) { host.balance() }
            }
            bind(String(localized: "Zoom pane"), "\r", [.command, .shift]) {
                host.togglePane(terminal.id)
            }
        }
        let settings = Preferences.shared
        if !forPalette, canTrigger(terminal) {
            for value in settings.shortcuts where value.valid && !value.conflicts(in: settings.shortcuts) {
                if let digit = value.digit {
                    bind(value.label, String(digit), [.control, .command]) {
                        self.trigger(value, on: terminal, fromKey: true)
                    }
                }
            }
        }
        bind(String(localized: "Increase font size"), "=") { settings.type.size = min(28, settings.type.size + 1) }
        bind(String(localized: "Decrease font size"), "-") { settings.type.size = max(8, settings.type.size - 1) }
        bind(String(localized: "Reset font size"), "0") { settings.type.size = TypeSettings().size }
        return keys
    }
}

struct HostContainer: UIViewControllerRepresentable {
    @Environment(\.scenePhase) private var phase

    var target: WorkspaceTarget?
    func makeUIViewController(context: Context) -> WorkspaceHost { WorkspaceHost(phase: phase, target: target) }
    static func dismantleUIViewController(_ controller: WorkspaceHost, coordinator: ()) {
        controller.rootView.fleet.shutdown()
    }
    func updateUIViewController(_ controller: WorkspaceHost, context: Context) {
        let scene = controller.rootView.scene
        if scene.phase != phase { scene.phase = phase }
    }
}

/// Mutating a value property of UIHostingController.rootView replaces the
/// hosting root. A keyboard can still be sending layout events to the
/// current sheet. Relay phase changes by reference for the entire scene.
@MainActor @Observable final class WorkspaceScene {
    var phase: ScenePhase
    init(_ phase: ScenePhase) { self.phase = phase }
}

struct HostedRoot: View {
    let fleet: Fleet
    let scene: WorkspaceScene
    var phase: ScenePhase { scene.phase }
    var body: some View {
        WindowRoot(fleet: fleet)
            .environment(\.scenePhase, phase)
    }
}

final class WorkspaceHost: UIHostingController<HostedRoot> {
    private var restoring: Task<Void, Never>?
    init(phase: ScenePhase, target: WorkspaceTarget? = nil) {
        let fleet = Fleet(target: target)
        // The first foreground window can start its verified login before
        // SwiftUI measures the terminal and the sidebar. Additional windows
        // still join the existing fleet after their views become available.
        let application = UIApplication.shared
        if phase != .background, application.applicationState != .background, application.isProtectedDataAvailable,
            fleet.windows.active == nil
        {
            fleet.start()
        }
        super.init(rootView: HostedRoot(fleet: fleet, scene: WorkspaceScene(phase)))
        fleet.panelDismissed = { [weak self] in
            self?.restoreShortcuts()
        }
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override var canBecomeFirstResponder: Bool { true }
    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        if rootView.fleet.currentTerminal?.keyboard != true { becomeFirstResponder() }
    }

    // Dismissing a sheet with an active text field can leave the system
    // with the sheet's commands until the first hardware key has passed.
    // Restore the responder on this window after UIKit finishes dismissing.
    private func restoreShortcuts() {
        restoring?.cancel()
        restoring = Task { @MainActor [weak self] in
            // The private WebKit preview and its parent may finish
            // dismissing on separate passes of the main run loop.
            for delay in [0, 32, 96, 230, 350] {
                if delay > 0 { do { try await Task.sleep(for: .milliseconds(delay)) } catch { return } }
                guard !Task.isCancelled, let self else { return }
                let fleet = rootView.fleet
                guard fleet.acceptsNavigation, fleet.panel == nil, fleet.notice == nil,
                    fleet.current?.notice == nil
                else { return }
                guard viewIfLoaded?.window?.isKeyWindow == true, presentedViewController == nil else { continue }
                if let active = fleet.currentTerminal,
                    fleet.current?.activeDocument != nil || active.showingChat || active.isFinding
                        || (active.keyboard && active.keepsControls)
                {
                    UIMenuSystem.main.setNeedsRebuild()
                    return
                }
                if isFirstResponder || becomeFirstResponder() {
                    UIMenuSystem.main.setNeedsRebuild()
                    return
                }
            }
        }
    }

    private var bindings: [WorkspaceKey] {
        guard rootView.phase == .active, presentedViewController == nil else { return [] }
        return rootView.fleet.workspaceKeys()
    }

    override var keyCommands: [UIKeyCommand]? {
        bindings.map { key in
            let command = UIKeyCommand(input: key.input, modifierFlags: key.flags, action: #selector(performBinding))
            command.discoverabilityTitle = key.title
            command.wantsPriorityOverSystemBehavior = true
            // Keep Settings on the comma key on Turkish Q keyboards.
            if key.input == "," { command.allowsAutomaticLocalization = false }
            return command
        }
    }

    @objc private func performBinding(_ command: UIKeyCommand) {
        bindings.first { $0.input == command.input && $0.flags == command.modifierFlags }?.action()
    }
}
