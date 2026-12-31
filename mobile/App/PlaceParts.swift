import MoonshipBridge
import SwiftUI

// What the places beside Agents have in common: the face of the row that is
// open beside its list, a computer that is away, and what was just done.

/// The soft face under the row open beside its list, as a sidebar marks the
/// one chosen; nothing under any other. A row's `listRowBackground`.
struct RowFace: View {
    let lit: Bool
    var corner: CGFloat = 12
    var inset = Measure.gap

    var body: some View {
        if lit {
            RoundedRectangle(cornerRadius: corner).fill(Color.primary.opacity(0.12)).padding(.horizontal, inset)
        } else {
            Color.clear
        }
    }
}

extension View {
    /// The row's face where it is the one chosen, and for its words what they
    /// stand on then: the grays of a page are too faint over it.
    func rowFace(lit: Bool) -> some View {
        transformEnvironment(\.wordsGround) { if lit { $0 = .chosen } }.listRowBackground(RowFace(lit: lit))
    }
}

/// The `id` of a task that asks a computer something: asked again once a
/// computer that was away is reached.
struct Asked<Of: Equatable>: Equatable {
    let of: Of
    let reached: Bool
}

extension Fleet {
    /// Connects a computer from a place that stays in front. Where it needs
    /// the person first, that question opens over the place.
    func reconnect(_ host: Computer) {
        guard !finished, computers.contains(where: { $0 === host }), !looks(at: host), let next = dial(host)
        else { return }
        switch next.state {
        case .login: panel = .login(next.id)
        case .verify, .replaced, .stopped: panel = .connection(next.id)
        default: break
        }
    }
}

/// A computer a place cannot ask now: its name, and the way to connect it.
struct AwayLine: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet

    var body: some View {
        NetLine(host, name: fleet.computerName(host), named: true, id: "away-connect") { fleet.reconnect(host) }
    }
}

@MainActor extension [Computer] {
    /// Those that are not connected and say so themselves. Of one that is
    /// reached through another of these, that one says it.
    var away: [Computer] { filter { host in !host.online && !contains { $0 === host.waitsFor } } }

    /// The line of one of them where it says that itself. Of the only one the
    /// page's foot does.
    func awayLine(of host: Computer) -> AwayLine? {
        count > 1 && away.contains { $0 === host } ? AwayLine(host: host) : nil
    }
}

extension View {
    /// `AwayLine` and other planes as rows of a plain list.
    func planeRow() -> some View {
        listRowInsets(EdgeInsets(top: 4, leading: Measure.margin, bottom: 4, trailing: Measure.margin))
            .listRowSeparator(.hidden).listRowBackground(Color.clear).selectionDisabled()
    }
}

/// What was just done, or why it was not, said at a place's foot for a moment.
struct Said: Equatable, Identifiable {
    /// What a person may do next, by its name.
    struct Way {
        let name: Text
        let id: String
        let go: () -> Void
    }

    let id = UUID()
    let words: String
    let way: Way?
    /// It is under way, and stays until its end is said.
    let busy: Bool

    init(_ words: String, way: Way? = nil, busy: Bool = false) {
        self.words = words
        self.way = way
        self.busy = busy
    }
    static func == (a: Said, b: Said) -> Bool { a.id == b.id }
}

/// The line that says it, gone after a while.
struct SaidLine: View {
    @Binding var said: Said?
    @Environment(\.footMargin) private var margin

    var body: some View {
        if let said {
            let way = said.way
            NoticeLine(
                Text(verbatim: said.words), busy: said.busy, actionTitle: way?.name ?? Text(verbatim: ""),
                actionID: way?.id,
                action: way.map { way in
                    {
                        withAnimation(.snappy) { self.said = nil }
                        way.go()
                    }
                }
            )
                .accessibilityElement(children: way == nil ? .combine : .contain)
                .accessibilityIdentifier("place-said")
                .padding(.horizontal, margin ?? Measure.margin).padding(.bottom, Measure.gap)
                .transition(.move(edge: .bottom).combined(with: .opacity))
                .task(id: said.id) {
                    AccessibilityNotification.Announcement(said.words).post()
                    guard !said.busy else { return }
                    try? await Task.sleep(for: way == nil ? NoticeLine.shown : NoticeLine.undone)
                    if !Task.isCancelled, self.said?.id == said.id { withAnimation(.snappy) { self.said = nil } }
                }
        }
    }
}

/// A place's foot: what was just done, and where its one computer is not
/// reached, the way to reach it, as at the foot of the agents' list.
struct PlaceFoot: View {
    let lone: Computer?
    @Binding var said: Said?
    @Environment(Fleet.self) private var fleet

    var body: some View {
        VStack(spacing: 0) {
            SaidLine(said: $said)
            if let host = lone, !host.online {
                MainAction("Connect", busy: host.returns) { fleet.reconnect(host) }
                    .accessibilityIdentifier("place-connect")
            }
        }
    }

    /// Under the place's title, while its one computer is not reached.
    static func subtitle(_ lone: Computer?) -> String? {
        guard let lone, !lone.online else { return nil }
        if lone.updating { return String(localized: "Updating…") }
        return lone.state == .dialing ? String(localized: "Connecting") : String(localized: "Not connected")
    }
}
