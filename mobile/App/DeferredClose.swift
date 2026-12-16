import MoonshipBridge
import SwiftUI

/// Keep the original processes alive until the undo window ends. Never
/// recreate a shell or resend the close request on a new connection.
@MainActor
final class DeferredClose: Identifiable {
    let id = UUID()
    let host: Computer
    let terminal: Terminal
    let helpers: [TerminalID]
    let duration: TimeInterval
    let interval: ClosedRange<Date>
    let deadline: ContinuousClock.Instant
    private let originals: [Terminal]
    private let link: UUID

    init?(_ host: Computer, id: TerminalID, helpers: [TerminalID], duration: TimeInterval) {
        let targets = [id] + helpers
        guard host.canInteract, let terminal = host.terminals[id],
            Set(targets).count == targets.count
        else { return nil }
        let originals = targets.compactMap { host.terminals[$0] }
        guard originals.count == targets.count else { return nil }
        self.host = host
        self.terminal = terminal
        self.helpers = helpers
        self.originals = originals
        self.link = host.connectionID
        self.duration = duration
        let now = Date()
        interval = now...now.addingTimeInterval(duration)
        deadline = .now + .seconds(duration)
    }

    var valid: Bool {
        host.canInteract && host.connectionID == link
            && originals.allSatisfy { host.terminals[$0.id] === $0 && $0.isClosing }
    }

    func pause() {
        for target in originals {
            target.pendingOpen = nil
            target.isClosing = true
            target.keyboard = false
            target.modifiers = 0
            target.locked = 0
        }
    }

    func release() {
        for target in originals { target.isClosing = false }
    }
}

extension Fleet {
    @discardableResult
    func prepareClose(_ host: Computer, id: TerminalID, helpers: [TerminalID]) -> Bool {
        guard !suspended, !locked, !finished, computers.contains(where: { $0 === host }),
            let close = DeferredClose(
                host, id: id, helpers: helpers, duration: UIAccessibility.isVoiceOverRunning ? 20 : 8)
        else { return false }
        cancelClose()
        close.pause()
        pendingClose = close
        return true
    }

    /// Close a tab. Ask first only when a program would be lost with it, or
    /// unsaved file drafts; else it goes at once, with Undo on the notice.
    func closeTab(_ host: Computer, id: TerminalID) {
        // A file in front is the tab that closes; its terminal stays.
        if let document = host.activeDocument, let terminal = host.terminals[id],
            terminal.projectDrafts.contains(where: { $0 === document })
        {
            host.closeDocument(document, in: terminal)
            return
        }
        host.terminals[id]?.keyboard = false
        let helpers = host.layout.ordered.filter { host.layout.parents[$0] == id }
        let drafts = host.terminals[id]?.projectDrafts.contains(where: \.retained) == true
        guard host.profile.mode == .moonship, helpers.isEmpty, !drafts, host.canInteract else {
            panel = .close(host.id, id)
            return
        }
        Task {
            let quiet: Bool
            if case .foreground(_, let running) = try? await host.request(.foreground(id)) {
                quiet = !running
            } else {
                quiet = false
            }
            guard host.terminals[id] != nil, panel == nil else { return }
            if !quiet || !prepareClose(host, id: id, helpers: []) { panel = .close(host.id, id) }
        }
    }

    func cancelClose() {
        pendingClose?.release()
        pendingClose = nil
    }

    func finishClose(_ ticket: DeferredClose) {
        guard pendingClose === ticket else { return }
        let valid =
            !suspended && !locked && !finished && panel == nil && notice == nil && ticket.host.notice == nil
            && ticket.valid && computers.contains(where: { $0 === ticket.host })
        cancelClose()
        if valid { ticket.host.perform(.close(ticket.terminal.id, ticket.helpers)) }
    }
}

struct CloseNotice: View {
    let ticket: DeferredClose
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                label
                actions.fixedSize()
            }
            VStack(alignment: .leading, spacing: 6) {
                label
                actions
            }
        }
        .padding(.horizontal, 14).padding(.vertical, 8)
        .frame(maxWidth: 470)
        .glassEffect(.regular, in: .rect(cornerRadius: 24))
        .padding(.horizontal, 10).padding(.top, 6)
        .accessibilityElement(children: .contain)
        .onChange(of: ticket.valid, initial: true) { _, valid in
            if !valid && fleet.pendingClose === ticket { fleet.cancelClose() }
        }
        .task(id: ticket.id) {
            do {
                try await Task.sleep(until: ticket.deadline, clock: .continuous)
                guard !Task.isCancelled, fleet.pendingClose === ticket else { return }
                if ContinuousClock.now > ticket.deadline + .seconds(1) {
                    fleet.cancelClose()
                } else {
                    fleet.finishClose(ticket)
                }
            } catch {}
        }
    }

    private var label: some View {
        HStack(spacing: 10) {
            TimelineView(.periodic(from: ticket.interval.lowerBound, by: 0.25)) { tick in
                let left = min(ticket.duration, max(0, ticket.interval.upperBound.timeIntervalSince(tick.date)))
                ZStack {
                    Circle().stroke(.secondary.opacity(0.22), lineWidth: 2.5)
                    Circle().trim(from: 0, to: left / ticket.duration)
                        .stroke(.tint, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                        .rotationEffect(.degrees(-90))
                    Text(verbatim: String(Int(ceil(left)))).font(.caption.weight(.semibold)).monospacedDigit()
                }
            }
            .frame(width: 30, height: 30).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text("Closing terminal").font(.subheadline.weight(.medium)).lineLimit(type.isAccessibilitySize ? 2 : 1)
                Text(verbatim: ticket.terminal.facts.displayName).font(.caption).foregroundStyle(.secondary).lineLimit(
                    1)
            }.frame(maxWidth: .infinity, alignment: .leading)
        }
    }
    private var actions: some View {
        HStack(spacing: 12) {
            Button("Close now", role: .destructive) { fleet.finishClose(ticket) }
                .font(.subheadline.weight(.medium)).foregroundStyle(StatusInk.error.color).frame(minHeight: 44)
                .accessibilityIdentifier("close-now")
            Button("Undo", action: fleet.cancelClose).prominentAction().accessibilityIdentifier("undo-close")
        }
    }
}
