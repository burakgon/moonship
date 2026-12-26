import MoonshipBridge
import SwiftUI

/// MCP Servers: which of them is on which computer, a card for each server and
/// a switch for each computer, which puts it there or takes it away. Nothing
/// goes anywhere by itself.
struct McpServersPage: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    /// What a person is to say yes to before a server goes, or is taken away.
    @State private var putting: McpServers.Question?
    @State private var removing: Removal?

    struct Removal {
        let name: String
        let host: Computer
    }

    private struct Reading: Equatable {
        let seen: Bool
        let hosts: [UUID]
    }

    private var hosts: [Computer] { fleet.moonships }
    private var lone: Computer? { hosts.count == 1 ? hosts.first : nil }

    var body: some View {
        @Bindable var place = fleet.morePlace
        let servers = place.servers
        let names = servers.names(hosts)
        Form {
            ForEach(names, id: \.self) { name in
                ServerCard(name: name, hosts: hosts, asked: asked) { on in
                    put(name, on: on)
                } remove: {
                    removing = Removal(name: name, host: $0)
                }
            }
            if names.isEmpty, !empty, !(lone?.online == false) { unread }
        }
        .accessibilityIdentifier("mcp-page")
        .overlay {
            if names.isEmpty, empty {
                CardsGround()
                ContentUnavailableView(
                    "No MCP servers yet", systemImage: MoreRow.mcp.symbol,
                    description: Text(
                        "Add one in Moonship’s window, in Settings › MCP Servers. Then choose here which of your computers have it."
                    ).foregroundStyle(Ink.secondary))
            } else if names.isEmpty, let lone, !lone.online {
                CardsGround()
                // The way to reach it is at the foot.
                if !lone.returns {
                    ContentUnavailableView("\(fleet.computerName(lone)) is not connected", systemImage: "wifi.slash")
                }
            }
        }
        .pageFoot(cards: true) { PlaceFoot(lone: lone, said: $place.said) }
        .navigationTitle("MCP Servers").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(PlaceFoot.subtitle(lone))
        .refreshable { await servers.read(hosts) }
        .task(id: Reading(seen: phase == .active, hosts: hosts.filter(Updates.ready).map(\.id))) {
            if phase == .active { await servers.read(hosts) }
        }
        .askInMiddle(
            Text(verbatim: putting.map { McpWords.title($0, fleet.computerName) } ?? ""), item: $putting,
            message: putting.map { Text(verbatim: McpWords.message($0, fleet.computerName)) }
        ) { question in
            let many = question.along.keys.count > 1
            if question.along.keys.isEmpty {
                Button("Put It There") { put(question, keys: false) }.accessibilityIdentifier("mcp-put")
            } else {
                Button(many ? "Send Them Along" : "Send It Along") { put(question, keys: true) }
                    .accessibilityIdentifier("mcp-put-with")
                Button(many ? "Without Them" : "Without It") { put(question, keys: false) }
                    .accessibilityIdentifier("mcp-put-without")
            }
        }
        .askInMiddle(
            Text("Remove \(removing?.name ?? "") from \(removing.map { fleet.computerName($0.host) } ?? "")?"),
            item: $removing, message: removing.map { Text(verbatim: McpWords.removal(alone: alone($0))) }
        ) { removal in
            Button("Remove", role: .destructive) {
                Task {
                    let left = await servers.remove(removal.name, from: removal.host, among: hosts)
                    if let left { place.say(ChatWords.sentences(left)) }
                }
            }
            .accessibilityIdentifier("mcp-remove")
        }
    }

    /// There is none, as far as any computer can say that now.
    private var empty: Bool {
        let states = hosts.map(fleet.morePlace.servers.state)
        return hosts.isEmpty
            || states.contains(nil) && states.allSatisfy { $0 == nil || $0 == .older || $0 == .away }
    }

    /// While none is known: why a computer tells of none.
    private var unread: some View {
        Section {
            ForEach(hosts) { host in
                if let state = fleet.morePlace.servers.state(of: host) {
                    ServerLine(host: host, line: McpWords.line(state)) {
                        if state == .older { ToUpdate(computer: host.id) }
                    }
                }
            }
        }
    }

    /// What a switch was turned to, while it is asked whether that is meant.
    private func asked(_ name: String, _ host: Computer) -> Bool? {
        if let removing, removing.name == name, removing.host === host { return false }
        if let putting, McpList.key(putting.along.name) == McpList.key(name),
            putting.targets.contains(where: { $0 === host })
        {
            return true
        }
        return nil
    }

    private func alone(_ removal: Removal) -> Bool {
        !fleet.morePlace.servers.has(removal.name, beside: removal.host, among: hosts)
    }

    private func put(_ name: String, on targets: [Computer]) {
        let (servers, hosts) = (fleet.morePlace.servers, hosts)
        Task { if let question = await servers.put(name, on: targets, among: hosts) { putting = question } }
    }

    private func put(_ question: McpServers.Question, keys: Bool) {
        let servers = fleet.morePlace.servers
        Task { await servers.put(question, keys: keys) }
    }
}

/// A server's card: its name, what it runs or leads to, and how it stands on
/// each computer.
private struct ServerCard: View {
    let name: String
    let hosts: [Computer]
    let asked: (String, Computer) -> Bool?
    let put: ([Computer]) -> Void
    let remove: (Computer) -> Void
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let servers = fleet.morePlace.servers
        let lacking = servers.lacking(name, among: hosts)
        Section {
            ForEach(hosts) { host in row(host) }
            if !lacking.isEmpty {
                Button("Put on All") { put(lacking) }.accessibilityIdentifier("mcp-put-all-" + name)
            }
        } header: {
            VStack(alignment: .leading, spacing: 2) {
                HeadingWords(Text(verbatim: name))
                if let shown = servers.model(name, among: hosts)?.shown, !shown.isEmpty {
                    Text(verbatim: shown).font(.footnote).foregroundStyle(Ink.secondary).textCase(nil)
                        .lineLimit(2).truncationMode(.middle)
                }
            }
            .listRowInsets(EdgeInsets(top: 12, leading: Measure.margin, bottom: 6, trailing: Measure.margin))
        }
    }

    private func row(_ host: Computer) -> some View {
        let servers = fleet.morePlace.servers
        let stand = servers.stand(name, on: host, among: hosts)
        let refusal = servers.refusal(name, on: host)
        var line = McpWords.line(stand)
        if case .goes = stand {} else if let refusal { line.why = McpWords.says(refusal, name: called) }
        let updates = stand == .older ? host.id : refusal?.updates(on: host.id)
        return Group {
            if stand.switches {
                VStack(alignment: .leading, spacing: 10) {
                    Toggle(isOn: isOn(host, stand)) { ServerWords(name: fleet.computerName(host), line: line) }
                        .toggleStyle(GreenSwitch()).disabled(waits(stand))
                        .accessibilityIdentifier("mcp-\(name)-on-\(host.profile.name)")
                    if let updates { ToUpdate(computer: updates) }
                }
                .padding(.vertical, 2)
            } else {
                ServerLine(host: host, line: line) { if let updates { ToUpdate(computer: updates) } }
            }
        }
    }

    private func called(_ computer: UUID) -> String {
        hosts.first { $0.id == computer }.map(fleet.computerName) ?? ""
    }

    private func waits(_ stand: McpServers.Stand) -> Bool { if case .goes = stand { true } else { false } }

    private func isOn(_ host: Computer, _ stand: McpServers.Stand) -> Binding<Bool> {
        Binding {
            asked(name, host) ?? stand.isOn
        } set: { on in
            if on { put([host]) } else { remove(host) }
        }
    }
}

/// How a server stands on a computer that has no switch for it now, and what
/// can be done about that.
private struct ServerLine<Deed: View>: View {
    let host: Computer
    let line: McpWords.Line
    @ViewBuilder let deed: Deed
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            ServerWords(name: fleet.computerName(host), line: line)
            if !type.isAccessibilitySize { Spacer(minLength: 0) }
            deed
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .contain)
    }
}

/// A computer's name, how the server stands there, and why under it.
private struct ServerWords: View {
    let name: String
    let line: McpWords.Line

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(verbatim: name)
            Text(verbatim: line.words).font(.subheadline).foregroundStyle(line.ink)
            if let why = line.why {
                Text(verbatim: why).font(.subheadline).foregroundStyle(Ink.secondary)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .combine)
    }
}

/// Leads to the page that brings the Moonship of a computer up to date.
private struct ToUpdate: View {
    let computer: UUID
    @Environment(\.morePages) private var pages

    var body: some View {
        Button {
            pages?.open(.updates(computer))
        } label: {
            Text("Update…").fixedSize()
        }
        .rowDeed()
        .accessibilityIdentifier("open-updates")
    }
}

/// How the MCP servers of a computer stand, and what is said before one goes
/// to another computer, in words.
@MainActor enum McpWords {
    struct Line: Equatable {
        let words: String
        var ink = Ink.secondary
        /// Why it is so, whole.
        var why: String?
    }

    static func line(_ stand: McpServers.Stand, bundle: Bundle = .main) -> Line {
        switch stand {
        case .goes(.put): Line(words: String(localized: "Being put there…", bundle: bundle))
        case .goes(.remove): Line(words: String(localized: "Being removed…", bundle: bundle))
        case .goes(.tries): Line(words: String(localized: "Being tried…", bundle: bundle))
        case .older: Line(words: String(localized: "Needs a newer Moonship", bundle: bundle))
        case .away: Line(words: String(localized: "Not connected", bundle: bundle))
        case .reading: Line(words: String(localized: "Reading…", bundle: bundle))
        case .unread(let why): Line(words: ChatWords.sentences(why), ink: Ink.failedText)
        case .missing: Line(words: String(localized: "Not there", bundle: bundle))
        case .another(let shown): Line(words: String(localized: "Another one: \(shown)", bundle: bundle))
        case .there(let server): line(server, bundle: bundle)
        }
    }

    private static func line(_ server: McpList.Server, bundle: Bundle) -> Line {
        switch server.state {
        case .untried: Line(words: String(localized: "Not tried yet", bundle: bundle))
        case .works where server.tools == 0: Line(words: String(localized: "Works · no tools", bundle: bundle))
        case .works where server.tools == 1: Line(words: String(localized: "Works · 1 tool", bundle: bundle))
        case .works: Line(words: String(localized: "Works · \(server.tools) tools", bundle: bundle))
        case .signIn: Line(words: String(localized: "Needs you to sign in", bundle: bundle), ink: Ink.waitingText)
        case .failed:
            Line(
                words: String(localized: "Failed", bundle: bundle), ink: Ink.failedText,
                why: server.why.isEmpty ? nil : ChatWords.sentences(server.why))
        }
    }

    /// `name`: what the phone calls a computer.
    static func says(_ refusal: McpServers.Refusal, name: (UUID) -> String, bundle: Bundle = .main) -> String {
        switch refusal {
        case .said(let why, _): ChatWords.sentences(why)
        case .gives(let source):
            String(
                localized: "\(name(source)) needs a newer Moonship before it can give this to others.", bundle: bundle)
        case .away(let source): String(localized: "\(name(source)) is not connected", bundle: bundle)
        }
    }

    // MARK: Before it goes

    static func title(
        _ question: McpServers.Question, _ name: (Computer) -> String, bundle: Bundle = .main
    ) -> String {
        let (server, computers) = (question.along.name, all(question.targets.map(name)))
        guard question.targets.count > 1 else {
            return String(localized: "Put \(server) on \(computers)?", bundle: bundle)
        }
        return String(
            localized: "mcp.put.several %@ %@", defaultValue: "Put \(server) on \(computers)?", bundle: bundle)
    }

    /// A line for each thing that a person has to know of it.
    static func message(
        _ question: McpServers.Question, _ name: (Computer) -> String, bundle: Bundle = .main
    ) -> String {
        let (along, source) = (question.along, name(question.source))
        var lines = [String]()
        if !along.keys.isEmpty {
            let kept = String(
                localized:
                    "It goes there over your own connections and is kept there as here. This phone keeps none of it.",
                bundle: bundle)
            lines.append(keys(along, bundle: bundle) + " " + kept)
        }
        if let program = along.program, !program.isEmpty {
            let starts = along.starts ?? program
            lines.append(
                String(localized: "There it starts as \(starts): \(program) is a place on \(source).", bundle: bundle))
        }
        if !along.places.isEmpty {
            lines.append(
                String(
                    localized:
                        "\(all(along.places)): on \(source). The other computer looks for the same place of its own.",
                    bundle: bundle))
        }
        lines += along.own.map { String(localized: "\($0) is each computer’s own.", bundle: bundle) }
        lines += along.leads.map {
            String(localized: "\($0) leads to \(source), and is reached only in the same network.", bundle: bundle)
        }
        return lines.joined(separator: "\n")
    }

    private static func keys(_ along: McpAlong, bundle: Bundle) -> String {
        let nameless =
            along.address
            ? String(localized: "a key in its address", bundle: bundle)
            : String(localized: "a key in its command", bundle: bundle)
        let names = along.keys.map { $0.isEmpty ? nameless : $0 }
        return switch (names.count, along.sure) {
        case (1, true): String(localized: "It has a key, \(all(names)).", bundle: bundle)
        case (1, false): String(localized: "It has what may be a key, \(all(names)).", bundle: bundle)
        case (let count, true): String(localized: "It has \(count) keys, \(all(names)).", bundle: bundle)
        default: String(localized: "It has what may be keys, \(all(names)).", bundle: bundle)
        }
    }

    private static func all(_ names: [String]) -> String { names.formatted(.list(type: .and)) }

    /// `alone`: no other computer has it.
    static func removal(alone: Bool, bundle: Bundle = .main) -> String {
        let gone = String(
            localized: "Its agents have it no more there, and what it was given there, as a key, is deleted.",
            bundle: bundle)
        return alone ? gone + " " + String(localized: "No other computer has it.", bundle: bundle) : gone
    }
}
