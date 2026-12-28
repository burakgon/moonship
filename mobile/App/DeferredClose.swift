import MoonshipBridge
import SwiftUI

/// A tab on its way to be closed, or all the tabs of one row of the list. Its
/// programs live until the time for Undo is over, or the person goes on to
/// something else. Never recreate a shell or resend the close request on a new
/// connection.
@MainActor @Observable
final class DeferredClose: Identifiable {
    /// For how long Undo is offered.
    static var moment: TimeInterval = 8

    let id = UUID()
    let host: Computer
    let terminal: Terminal
    let duration: TimeInterval
    /// When that time is over; none while it waits.
    private var ends: Date?
    private var left: TimeInterval
    @ObservationIgnored private var clock: Task<Void, Never>?
    /// The Terminals of the tabs, then the helpers that close with them.
    private let targets: [Terminal]
    /// So many of those are tabs.
    private let tabs: Int
    private let link: UUID

    init?(
        _ host: Computer, id: TerminalID, with others: [TerminalID] = [], helpers: [TerminalID], duration: TimeInterval
    ) {
        let ids = [id] + others + helpers
        guard host.canInteract, let terminal = host.terminals[id], Set(ids).count == ids.count else { return nil }
        let targets = ids.compactMap { host.terminals[$0] }
        guard targets.count == ids.count else { return nil }
        self.host = host
        self.terminal = terminal
        self.targets = targets
        self.tabs = 1 + others.count
        self.link = host.connectionID
        self.duration = duration
        left = duration
    }

    var name: String { terminal.called }
    /// It was closed over a connection that is there still.
    var reached: Bool { host.online && host.connectionID == link }
    /// It was closed elsewhere meanwhile, or another took its place.
    var gone: Bool { requests.isEmpty }

    /// What closes: what has ended by itself meanwhile does not. Each tab is
    /// asked for with all the helpers, of which its computer closes its own.
    var requests: [Request] {
        let there = { (one: Terminal) in self.host.terminals[one.id] === one }
        let helpers = targets.dropFirst(tabs).filter(there).map(\.id)
        return targets.prefix(tabs).filter(there).map { .close($0.id, helpers) }
    }

    /// How much of the time for Undo is left.
    func left(at now: Date) -> TimeInterval {
        ends.map { min(duration, max(0, $0.timeIntervalSince(now))) } ?? left
    }

    /// The time goes on, and `over` comes at its end.
    func run(_ over: @escaping @MainActor () -> Void) {
        guard clock == nil else { return }
        let left = left
        ends = .now + left
        clock = Task {
            do { try await Task.sleep(for: .seconds(left)) } catch { return }
            over()
        }
    }

    /// The app is looked away from, as at Control Center: the time waits.
    func wait() {
        left = left(at: .now)
        ends = nil
        clock?.cancel()
        clock = nil
    }

    func pause() {
        for target in targets {
            target.pendingOpen = nil
            target.isClosing = true
            target.keyboard = false
            target.modifiers = 0
            target.locked = 0
        }
    }

    func release() {
        wait()
        for target in targets { target.isClosing = false }
    }

    /// Files chosen for messages that nobody sends any more.
    func dropFiles() {
        for chat in targets.compactMap(\.conversation) { ChatWriting.of(chat).dropFiles() }
    }
}

/// A tab that is there still, though it was to close: its computer was not
/// reached. Said for a moment.
struct Unclosed {
    let host: Computer
    let name: String
}

extension Fleet {
    /// Closes a tab and the helpers named with it, once the time for Undo is
    /// over, and as one with it `others`. One that is closing already is closed
    /// now.
    @discardableResult
    func prepareClose(
        _ host: Computer, id: TerminalID, with others: [TerminalID] = [], helpers: [TerminalID]
    ) -> Bool {
        guard !suspended, !locked, !finished, computers.contains(where: { $0 === host }) else { return false }
        finishClose()
        guard
            let close = DeferredClose(
                host, id: id, with: others, helpers: helpers,
                duration: UIAccessibility.isVoiceOverRunning ? 20 : DeferredClose.moment)
        else { return false }
        unclosed = nil
        close.pause()
        pendingClose = close
        run(close)
        return true
    }

    /// The time for Undo goes on.
    func run(_ close: DeferredClose) { close.run { [weak self] in self?.finishClose(close) } }

    /// Close a tab. Ask first only when a program, its helpers or words that
    /// were not sent would be lost with it; else it goes at once, with Undo on
    /// the notice. Several tabs of one row (`others`) are asked about as one.
    /// Drafts of files stay on this device. `file`: a file in front is the tab
    /// that closes; a row of the list means its agent's.
    func closeTab(_ host: Computer, id: TerminalID, with others: [TerminalID] = [], file: Bool = true) {
        if file, let document = host.activeDocument, let terminal = host.terminals[id],
            terminal.projectDrafts.contains(where: { $0 === document })
        {
            host.closeDocument(document, in: terminal)
            return
        }
        // Closed once more, it needs no Undo.
        if let close = pendingClose, close.terminal === host.terminals[id] { return finishClose(close) }
        host.terminals[id]?.keyboard = false
        let quiet =
            others.isEmpty && host.profile.mode == .moonship
            && !host.layout.ordered.contains { host.layout.parents[$0] == id }
            && host.terminals[id]?.holdsWords != true
        guard quiet, host.canInteract else {
            panel = .close(host.id, id, with: others)
            return
        }
        Task {
            let quiet: Bool
            if case .foreground(_, let running) = try? await host.request(.foreground(id)) {
                quiet = !running
            } else {
                quiet = false
            }
            guard host.terminals[id] != nil else { return }
            if quiet, prepareClose(host, id: id, helpers: []) {
                // Something else is in front by now.
                if panel != nil { finishClose() }
            } else if panel == nil {
                panel = .close(host.id, id)
            }
        }
    }

    /// Undo: nothing was closed.
    func cancelClose() {
        pendingClose?.release()
        pendingClose = nil
    }

    /// Closes the tab now: its time is over, or the person goes on to
    /// something else. `ticket`: that one alone.
    func finishClose(_ ticket: DeferredClose? = nil) {
        guard let close = pendingClose, ticket == nil || ticket === close else { return }
        pendingClose = nil
        if close.gone || !computers.contains(where: { $0 === close.host }) {
            close.release()
        } else if close.reached {
            send(close)
        } else {
            close.release()
            unclosed = Unclosed(host: close.host, name: close.name)
        }
    }

    /// Asks the computer, once. The app has a moment for its answer, should
    /// it be left meanwhile.
    private func send(_ close: DeferredClose) {
        let host = close.host
        guard host.profile.mode == .moonship, let bridge = host.bridge else {
            close.release()
            for request in close.requests { host.perform(request) }
            return
        }
        close.wait()
        let awake = Awake()
        Task {
            defer { awake.end() }
            do {
                for request in close.requests { _ = try await bridge.request(request) }
                close.dropFiles()
                // A helper that got a tab of its own meanwhile stays open: its
                // computer closes those alone that are under this tab. Its list
                // without the rest is here by now.
                try? await Task.sleep(for: .seconds(0.5))
                close.release()
            } catch {
                close.release()
                if host.bridge === bridge, host.online {
                    host.notice = error.localizedDescription
                } else {
                    // Whether it got there, its tabs tell once it is reached again.
                    host.unanswered.append(close.terminal)
                }
            }
        }
    }
}

/// The app stays awake for what it has begun, should it be left meanwhile:
/// until `end`, or as long as the system lets it.
@MainActor final class Awake {
    private var task = UIBackgroundTaskIdentifier.invalid
    /// So many keep it awake now.
    private(set) static var held = 0

    init() {
        task = UIApplication.shared.beginBackgroundTask { self.end() }
        if task != .invalid { Self.held += 1 }
    }

    func end() {
        guard task != .invalid else { return }
        UIApplication.shared.endBackgroundTask(task)
        task = .invalid
        Self.held -= 1
    }
}

/// Who needs the screen lit: it does not lock while there is one. Each says so for itself, and takes back its
/// own alone.
@MainActor enum LitScreen {
    private static var who = Set<ObjectIdentifier>()

    static func keep(_ one: AnyObject, _ isLit: Bool) {
        if isLit { who.insert(ObjectIdentifier(one)) } else { who.remove(ObjectIdentifier(one)) }
        UIApplication.shared.isIdleTimerDisabled = !who.isEmpty
    }
}

extension Fleet {
    /// The session of the closing tab's computer is in sight: its foot
    /// tells the close, else the window's top does.
    var closesInSession: Bool {
        guard let host = pendingClose?.host ?? unclosed?.host else { return false }
        return showsDetail && current === host && openPages.isEmpty
    }
}

/// The line that tells a tab is closing, with the time left on its ring and
/// Undo; a long press closes it now. Or that one was not closed.
struct CloseNotice: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let ticket = fleet.pendingClose {
            TimelineView(.periodic(from: .now, by: 0.25)) { tick in
                NoticeLine(
                    Text("“\(ticket.name)” is closing"), remaining: ticket.left(at: tick.date) / ticket.duration,
                    undoID: "undo-close", undo: fleet.cancelClose)
            }
            .frame(maxWidth: 470)
            .contextMenu {
                Button("Close Now", systemImage: "xmark", role: .destructive) { fleet.finishClose(ticket) }
                    .accessibilityIdentifier("close-now")
            }
            .accessibilityElement(children: .contain)
            .accessibilityAction(named: Text("Close Now")) { fleet.finishClose(ticket) }
            .onChange(of: ticket.reached && !ticket.gone, initial: true) { _, there in
                if !there { fleet.finishClose(ticket) }
            }
            .id(ticket.id)
        } else if let unclosed = fleet.unclosed {
            let words = String(localized: "“\(unclosed.name)” was not closed.")
            NoticeLine(Text(verbatim: words), undo: nil)
                .frame(maxWidth: 470)
                .id(words).accessibilityIdentifier("tab-not-closed")
                .onAppear { AccessibilityNotification.Announcement(words).post() }
                // Under a sheet nobody reads it.
                .task(id: fleet.panel == nil) {
                    guard fleet.panel == nil else { return }
                    try? await Task.sleep(for: NoticeLine.shown)
                    if !Task.isCancelled { fleet.unclosed = nil }
                }
        }
    }
}
