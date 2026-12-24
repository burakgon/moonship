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
    func workspaceKeys() -> [WorkspaceKey] {
        guard !locked, started, notice == nil, current?.notice == nil, panel == nil else { return [] }
        var keys = [WorkspaceKey]()
        func bind(
            _ title: LocalizedStringResource, _ input: String, _ flags: UIKeyModifierFlags = .command,
            _ action: @escaping @MainActor () -> Void
        ) {
            keys.append(WorkspaceKey(title: String(localized: title), input: input, flags: flags, action: action))
        }
        bind("Search", "p") {
            // The search is the agents' list's.
            self.homeTab = .agents
            self.compactColumn = .sidebar
            self.putList(away: false)
            self.searchRequested += 1
        }
        bind("New Work", "n") { self.startWorkspace() }
        bind("Next Waiting Agent", "j") { self.nextWaitingAgent() }
        // The lit row of the list, where that is beside the work.
        if expanded, let step = stepInFront {
            bind("Move Up", UIKeyCommand.inputUpArrow, [.control, .alternate, .command]) { step(true) }
            bind("Move Down", UIKeyCommand.inputDownArrow, [.control, .alternate, .command]) { step(false) }
        }
        // A page over the session has the keys: none of them is the Terminal's.
        guard let host = current, let terminal = host.selectedTerminal, showsDetail, openPages.isEmpty else {
            return keys
        }
        bind("New Tab", "t") { self.newTerminal(on: host) }
        bind("Close Tab", "w") { self.closeTab(host, id: terminal.id) }
        bind("Find", "f") {
            if terminal.isFinding { terminal.endFind(staying: true) } else { terminal.isFinding = true }
        }
        bind("Changes", "g", [.command, .alternate]) {
            self.open(.changes, of: terminal.id, on: host)
        }
        bind("Copy Mode", "c", [.command, .shift]) { self.panel = .copyMode(host.id, terminal.id) }
        // The history, as the keys of a terminal on the computer read it.
        if !terminal.showingChat && (!terminal.raw || terminal.visible != nil) {
            bind("Earliest Output", UIKeyCommand.inputUpArrow) { terminal.earliestOutput() }
            bind("Live Output", UIKeyCommand.inputDownArrow) { terminal.bottom() }
            bind("Previous Page", UIKeyCommand.inputUpArrow, [.command, .shift]) {
                terminal.historyPage(forward: false)
            }
            bind("Next Page", UIKeyCommand.inputDownArrow, [.command, .shift]) { terminal.historyPage(forward: true) }
            bind("Previous Prompt", UIKeyCommand.inputUpArrow, [.command, .alternate, .shift]) {
                terminal.jumpPrompt(forward: false)
            }
            bind("Next Prompt", UIKeyCommand.inputDownArrow, [.command, .alternate, .shift]) {
                terminal.jumpPrompt(forward: true)
            }
        }
        let order = host.projects.row(for: terminal.id)?.terminals ?? host.layout.ordered
        for (i, id) in order.prefix(9).enumerated() {
            bind("Terminal \(i + 1)", String(i + 1)) { host.selectFromKeyboard(id) }
        }
        if let index = order.firstIndex(of: terminal.id), order.count > 1 {
            bind("Previous Tab", "[", [.command, .shift]) {
                host.selectFromKeyboard(order[(index + order.count - 1) % order.count])
            }
            bind("Next Tab", "]", [.command, .shift]) { host.selectFromKeyboard(order[(index + 1) % order.count]) }
        }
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
    // It takes the keys' commands, never words: a menu that opens (its
    // type-to-select) reloads the first responder's input views, and the
    // system would raise its keyboard for this controller.
    override var inputView: UIView? { noKeyboard }
    private let noKeyboard = UIView(frame: .zero)

    // The size class is the system's (0.32): a Duo's cover is compact, its
    // inner screen regular, as a tablet's window is.
    override func viewWillLayoutSubviews() {
        super.viewWillLayoutSubviews()
        fit()
    }
    override func viewDidLoad() {
        super.viewDidLoad()
        registerForTraitChanges(UITraitCollection.systemTraitsAffectingVerticalBarEdge) { (self: Self, _) in
            self.fit()
        }
    }
    private func fit() {
        let size = view.bounds.size
        guard size.width > 0, size.height > 0 else { return }
        let fleet = rootView.fleet
        let short = PaneSpace.short(size)
        if fleet.short != short { fleet.short = short }
        let side = traitCollection.verticalBarEdge != .unspecified
        if fleet.sideBar != side { fleet.sideBar = side }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        let fleet = rootView.fleet
        let active = fleet.currentTerminal
        let written =
            fleet.newWorkInSight ? fleet.startDraft.typing : active?.keyboard == true || active?.chatKeyboard != nil
        if !written { becomeFirstResponder() }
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
                if keysInUse(fleet) || isFirstResponder || becomeFirstResponder() {
                    UIMenuSystem.main.setNeedsRebuild()
                    return
                }
            }
        }
    }

    /// A field has the keys, and keeps them: that of new work while it is
    /// written in, whatever session is under its page, else the session's own.
    private func keysInUse(_ fleet: Fleet) -> Bool {
        if fleet.newWorkInSight { return fleet.startDraft.typing }
        guard let active = fleet.currentTerminal else { return false }
        return fleet.current?.activeDocument != nil || active.showingChat || active.isFinding
            || active.chatKeyboard != nil || (active.keyboard && active.keepsControls)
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
