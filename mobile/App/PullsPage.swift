import MoonshipBridge
import SwiftUI

/// The open pull requests of every computer's workspaces, each opening its
/// page over the list. They come from the computers' own notes, not from
/// GitHub, which the page itself asks.
struct PullsPage: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.openURL) private var openURL

    /// What a computer has to show here.
    private enum Stand: Equatable {
        case some, none, asking, away, older
        case failed(Refusal)
    }

    private var hosts: [Computer] { fleet.moonships }
    private var lone: Computer? { hosts.count == 1 ? hosts.first : nil }

    private func stand(_ host: Computer) -> Stand {
        let open = fleet.morePlace.open(on: host)
        if open?.isEmpty == false { return .some }
        guard host.online else { return .away }
        guard host.projects.catalog != nil else {
            if host.projects.older { return .older }
            return host.projects.failure.map { .failed(Refusal($0)) } ?? .asking
        }
        guard host.readsPulls else { return .older }
        if let why = fleet.morePlace.refused[host.id] { return .failed(why) }
        return open == nil ? .asking : .none
    }

    var body: some View {
        @Bindable var place = fleet.morePlace
        let stands = hosts.map { ($0, stand($0)) }
        // Where nothing is to be listed, one sentence stands for them all.
        let bare = !stands.contains { $0.1 == .some }
        List {
            ForEach(stands, id: \.0.id) { host, stand in
                Section {
                    if lone == nil, stand != .away, !(bare && stand == .none) {
                        TitleRow(Text(verbatim: fleet.computerName(host)), first: host === stands.first?.0)
                    }
                    section(host, stand, bare: bare)
                }
            }
        }
        .listStyle(.plain)
        .environment(\.defaultMinListRowHeight, 30)
        .accessibilityIdentifier("pulls-page")
        .overlay { if bare { emptiness(stands.map(\.1)) } }
        .pageFoot { PlaceFoot(lone: lone, said: $place.said) }
        .navigationTitle("Pull Requests").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(PlaceFoot.subtitle(lone))
        .refreshable { for host in hosts { await place.read(host) } }
    }

    @ViewBuilder private func section(_ host: Computer, _ stand: Stand, bare: Bool) -> some View {
        switch stand {
        case .some:
            hosts.awayLine(of: host)?.planeRow()
            ForEach(fleet.morePlace.open(on: host) ?? [], id: \.workspace) { row($0, on: host) }
        case .away: hosts.awayLine(of: host)?.planeRow()
        case .none: if !bare { sentence(Text("None open"), Ink.secondary) }
        case .asking: if !bare { sentence(Text("Reading…"), Ink.secondary) }
        case .older:
            if lone == nil || !bare {
                UpdateLine(words: Text("Update Moonship there to see its pull requests here."), host: host)
                    .font(.subheadline).planeRow()
            }
        case .failed(let why):
            if why.unanswered {
                NetLine(
                    .failed, text: Text("\(fleet.computerName(host)) did not answer"), actionTitle: Text("Try Again"),
                    actionID: "pulls-again"
                ) {
                    Task { await fleet.morePlace.read(host) }
                }
                .planeRow()
            } else {
                sentence(Text(verbatim: ChatWords.sentences(why.words)), Ink.failedText)
            }
        }
    }

    private func sentence(_ words: Text, _ ink: Color) -> some View {
        words.font(.subheadline).foregroundStyle(ink).planeRow()
    }

    /// Its page stands on a Terminal of its workspace. Where none is open
    /// there it is read on GitHub.
    @ViewBuilder private func row(_ note: PullNote, on host: Computer) -> some View {
        // Of one repository of several it is called with its name.
        let key = Data(note.workspace.utf8)
        let row = host.projects.row(holding: key)
        let several = host.projects.called(key) != nil
        let called = host.projects.called(note.number, of: key)
        let project = row.map { ReviewSource.visible(host.projects.projectName($0)) } ?? ""
        let name = row?.workspace.map { host.projects.workspaceName($0) } ?? "#\(note.number)"
        Group {
            if let row, let terminal = host.projects.preferred(in: row), host.terminals[terminal] != nil {
                NavigationLink(value: WorkRoute(.pull, terminal, on: host, in: several ? key : nil)) {
                    PullLine(note: note, called: called, name: name, project: project, opens: "chevron.right")
                }
                .navigationLinkIndicatorVisibility(.hidden)
            } else if let page = note.page {
                Button {
                    openURL(page)
                } label: {
                    PullLine(note: note, called: called, name: name, project: project, opens: "arrow.up.right")
                }
                .buttonStyle(.plain)
                .accessibilityHint("Opens it on GitHub")
            } else {
                PullLine(note: note, called: called, name: name, project: project, opens: nil)
            }
        }
        .opacity(host.online ? 1 : 0.6)
        .accessibilityIdentifier("pull-row-" + (several ? called : "\(note.number)"))
        .listRowInsets(EdgeInsets(top: 9, leading: Measure.margin, bottom: 9, trailing: Measure.margin))
        .listRowSeparator(.hidden)
    }

    @ViewBuilder private func emptiness(_ stands: [Stand]) -> some View {
        if stands.isEmpty {
            ContentUnavailableView(
                "No open pull requests", systemImage: MoreRow.pulls.symbol,
                description: Text("These come from computers that run Moonship.").foregroundStyle(Ink.secondary))
        } else if stands.contains(.none) {
            ContentUnavailableView(
                "No open pull requests", systemImage: MoreRow.pulls.symbol,
                description: Text("A workspace opens one from its changes.").foregroundStyle(Ink.secondary))
        } else if stands.contains(.asking) {
            ProgressView()
        } else if let lone {
            if stands == [.older] {
                ContentUnavailableView {
                    Label("No open pull requests", systemImage: MoreRow.pulls.symbol)
                } description: {
                    Text("Update Moonship there to see its pull requests here.").foregroundStyle(Ink.secondary)
                } actions: {
                    UpdateWay(host: lone)
                }
            } else if stands == [.away], !lone.returns {
                // The way to reach it is at the foot.
                ContentUnavailableView("\(fleet.computerName(lone)) is not connected", systemImage: "wifi.slash")
            }
        }
    }
}

/// A pull request's row: at its head how it stands, then its name, and under
/// it its number, its project and what holds it.
private struct PullLine: View {
    let note: PullNote
    let called: String
    /// The workspace's, where the computer does not tell the request's own.
    let name: String
    let project: String
    /// The sign at the end: a page here, or one outside.
    let opens: String?
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1

    private var facts: String {
        [
            called, project, note.state == "draft" ? String(localized: "draft") : "",
        ]
            .filter { !$0.isEmpty }.joined(separator: " · ")
    }

    var body: some View {
        let stand = PullStand(note)
        let signs = min(scale, 1.5)
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6))
            : AnyLayout(HStackLayout(alignment: .top, spacing: 12))
        layout {
            Group {
                if stand.sign == .idle {
                    Image(systemName: MoreRow.pulls.symbol).foregroundStyle(Ink.secondary)
                } else {
                    StatusGlyph(state: stand.sign, size: 18 * signs)
                }
            }
            .frame(width: 20 * signs, height: 22 * signs)
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: note.title.isEmpty ? name : note.title).font(.body.weight(.medium)).lineLimit(2)
                line(stand).font(.subheadline)
            }
            if !type.isAccessibilitySize {
                Spacer(minLength: 4)
                if let opens { WaySign(name: opens).frame(height: 22 * signs) }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(
            Text(
                verbatim: [note.title.isEmpty ? name : note.title, facts, stand.words].filter { !$0.isEmpty }
                    .joined(separator: ", "))
        )
        .accessibilityAddTraits(opens == nil ? [] : .isButton)
    }

    /// A long project's name gives way before what holds the request does.
    @ViewBuilder private func line(_ stand: PullStand) -> some View {
        let state = Text(verbatim: stand.words).foregroundStyle(stand.ink)
        if type.isAccessibilitySize {
            Text(verbatim: facts).foregroundStyle(Ink.secondary)
            if !stand.words.isEmpty { state }
        } else {
            HStack(spacing: 0) {
                Text(verbatim: facts).foregroundStyle(Ink.secondary).truncationMode(.middle)
                if !stand.words.isEmpty {
                    Text(verbatim: " · ").foregroundStyle(Ink.secondary)
                    state.layoutPriority(1)
                }
            }
            .lineLimit(1)
        }
    }
}

/// How a pull request stands, as its row says it: the first thing that holds
/// it back, else how far it is.
struct PullStand: Equatable {
    let sign: StatusGlyph.State
    let words: String
    let ink: Color

    init(_ note: PullNote) {
        let found: (StatusGlyph.State, String, Color) =
            if note.conflict {
                (.failed, String(localized: "conflicts"), Ink.failedText)
            } else if note.checks == "failing" {
                (.failed, String(localized: "checks fail"), Ink.failedText)
            } else if note.review == "changes" {
                (.question, String(localized: "changes asked for"), Ink.waitingText)
            } else if note.checks == "running" {
                (.working, String(localized: "checks running"), Ink.secondary)
            } else if note.review == "required" {
                (.idle, String(localized: "waits for a review"), Ink.secondary)
            } else if note.review == "approved" {
                (.done, String(localized: "approved"), Ink.secondary)
            } else if note.checks == "passing" {
                (.done, String(localized: "checks passed"), Ink.secondary)
            } else {
                (.idle, "", Ink.secondary)
            }
        (sign, words, ink) = found
    }
}
