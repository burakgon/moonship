import MoonshipBridge
import SwiftUI

/// The words of the question before all of a chat goes on elsewhere.
@MainActor enum ChatCarryWords {
    /// From so many bytes on it is said how much goes over the line.
    private static let much = 20e6

    /// What an account has left, at the end of its row.
    static func left(_ reading: PlanReading?) -> String? {
        guard let reading else { return nil }
        if reading.problem == .signedOut { return String(localized: "signed out") }
        guard let window = reading.shown else { return nil }
        return window.used >= 100 ? String(localized: "used up") : String(localized: "\(window.left)% left")
    }

    private static func who(_ name: String, _ reading: PlanReading?) -> String? {
        guard let reading else { return nil }
        if reading.problem == .signedOut {
            return String(localized: "\(name) is not signed in: its Terminal asks for that first.")
        }
        return reading.shown.map { String(localized: "\(name): \(PlanWords.left($0)).") }
    }

    private static func reads(_ tokens: Double?) -> String {
        tokens.map { String(localized: "It reads the whole conversation once more: about \(ChatCount.tokens($0)) tokens.") }
            ?? String(localized: "It reads the whole conversation once more.")
    }

    private static func behind(_ names: [String]) -> String? {
        let names = names.compactMap { name -> String? in
            let line = ChatVisible.text(name.split(whereSeparator: \.isNewline).first.map(String.init) ?? "")
            return line.isEmpty ? nil : line.count > 40 ? String(line.prefix(40)) + "…" : line
        }
        guard !names.isEmpty else { return nil }
        let shown =
            names.count > 3
            ? String(localized: "\(names.prefix(2).joined(separator: ", ")) and \(names.count - 2) more")
            : StartWords.listed(names)
        return String(localized: "What runs in the background stays here: \(shown).")
    }

    static func account(_ name: String, reading: PlanReading?, tokens: Double?, behind names: [String]) -> [String] {
        [
            String(
                localized:
                    "A copy of the whole conversation goes on in a tab of its own, with the same model, effort and permissions. This one stays as it is."
            ), who(name, reading),
            reads(tokens) + " "
                + String(localized: "A new chat that starts with a summary reads less, and knows less."),
            behind(names),
        ].compactMap(\.self)
    }

    static func computer(
        _ place: ChatCarryPlace, _ look: CarryLook, reading: PlanReading?, tokens: Double?, works: Bool
    ) -> [String] {
        if let why = look.why { return [ChatWords.local(why)] }
        var lines = [String]()
        if let code = look.code {
            lines.append(
                works
                    ? String(
                        localized:
                            "The whole conversation goes there with its code, once this turn ends. This one stays to be read."
                    )
                    : String(localized: "The whole conversation goes there with its code. This one stays to be read."))
            let name = ChatVisible.text(code.name)
            var goes = [
                code.branch?.nilIfEmpty.map {
                    String(localized: "\(name) on \(ChatVisible.text($0)) goes along as it is.")
                } ?? String(localized: "\(name) goes along as it is.")
            ]
            if let commits = code.commits, commits > 0 {
                goes.append(
                    commits == 1
                        ? String(localized: "1 commit in it is on no server.")
                        : String(localized: "\(commits) commits in it are on no server."))
            }
            if let changed = code.changed, changed > 0 {
                goes.append(
                    changed == 1
                        ? String(localized: "1 file changed since the last commit.")
                        : String(localized: "\(changed) files changed since the last commit."))
            }
            lines.append(goes.joined(separator: " "))
            if let there = look.place {
                let folder = ChatVisible.text(there.folder)
                lines.append(
                    there.how == "made"
                        ? String(localized: "It is not there yet, so it is made in \(folder).")
                        : String(
                            localized:
                                "There it is in \(folder). Where that has other work, it gets a folder of its own."))
            }
        } else {
            lines.append(
                works
                    ? String(localized: "The whole conversation goes there, once this turn ends. This one stays to be read.")
                    : String(localized: "The whole conversation goes there. This one stays to be read."))
            lines.append(String(localized: "Its folder is in no repository, so the files in it stay here."))
        }
        if let profile = place.profile, let who = who(profile.name.nilIfEmpty ?? profile.title, reading) { lines.append(who) }
        lines.append(reads(tokens))
        if let size = look.size, size >= much {
            lines.append(String(localized: "About \(Int((size / 1e6).rounded())) MB are sent."))
        }
        if let behind = behind(look.behind ?? []) { lines.append(behind) }
        let keys = keys(look)
        if !keys.isEmpty {
            let named = StartWords.listed(keys.map { ChatVisible.text($0) })
            lines.append(
                keys.count == 1
                    ? String(localized: "\(named) may hold a key, so it stays here unless you send it along.")
                    : String(localized: "\(named) may hold keys, so they stay here unless you send them along."))
        }
        return lines
    }

    static func keys(_ look: CarryLook) -> [String] { look.why == nil ? (look.code?.private ?? []).map(\.path) : [] }

    /// What can be ticked: the files with keys in them, or that a turn its plan stopped goes on at once.
    static func tick(_ look: CarryLook, stopped: Bool) -> String? {
        let keys = keys(look)
        if look.why != nil { return nil }
        switch keys.count {
        case 0: return stopped ? go : nil
        case 1: return String(localized: "Send \(ChatVisible.text(keys[0])) along")
        default: return String(localized: "Send these \(keys.count) files along")
        }
    }

    static var go: String { String(localized: "Send “continue” there at once") }
}

/// The question itself: what goes, where to and what it costs, then the ways on. Of several computers it
/// is a list of them first.
struct ChatCarrySheet: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let ask: ChatCarryAsk
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @State private var look: CarryLook?
    @State private var ticked: Bool

    init(host: Computer, terminal: Terminal, feed: ChatFeed, ask: ChatCarryAsk) {
        (self.host, self.terminal, self.feed, self.ask) = (host, terminal, feed, ask)
        if case .account(_, limit: true) = ask { _ticked = State(initialValue: true) } else { _ticked = State(initialValue: false) }
    }

    var body: some View {
        NavigationStack {
            List {
                switch ask {
                case .account(let id, _):
                    if let profile = host.agentProfiles?.first(where: { $0.id == id }) { account(profile) }
                case .computer(let place, let others): computer(place, others)
                case .computers: computers
                }
            }
            .sheetTitle(title)
        }
        .fittedSheet()
        .sheetGround(theme.raisedSheet)
        .accessibilityIdentifier("carry-question")
    }

    private var title: LocalizedStringKey {
        switch ask {
        case .account(let id, _):
            let profile = host.agentProfiles?.first { $0.id == id }
            return "Continue as \(profile.map(name) ?? "")?"
        case .computer(let place, _): return "Continue on \(place.called)?"
        case .computers: return "Continue on"
        }
    }

    private func name(_ profile: AgentProfile) -> String { profile.name.nilIfEmpty ?? profile.title }

    private func says(_ lines: [String]) -> some View {
        ForEach(lines, id: \.self) { line in
            Text(verbatim: line).font(.subheadline).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityIdentifier("carry-line")
    }

    private func button(_ title: LocalizedStringKey, _ id: String, main: Bool = false, press: @escaping () -> Void)
        -> some View
    {
        Button(action: press) { Text(title).frame(maxWidth: .infinity, minHeight: 30) }
            .buttonStyle(ProminentWhen(main: main)).buttonBorderShape(.capsule)
            .font(.subheadline.weight(.semibold)).accessibilityIdentifier(id)
            .listRowSeparator(.hidden)
    }

    @ViewBuilder private func account(_ profile: AgentProfile) -> some View {
        Section {
            says(
                ChatCarryWords.account(
                    name(profile), reading: host.plans[profile.id], tokens: feed.tokensHeld,
                    behind: feed.running.map { $0.about ?? $0["short"]?.string ?? $0["what"]?.string ?? "" }))
        }
        if feed.planStands {
            Section { Toggle(isOn: $ticked) { Text(verbatim: ChatCarryWords.go) }.toggleStyle(GreenSwitch()) }
        }
        Section {
            button("Continue", "carry-continue", main: true) {
                dismiss()
                fleet.carry(feed, in: terminal, on: host, as: profile, go: feed.planStands && ticked)
            }
            .disabled(feed.busy && !feed.planStands)
            button("Start with a Summary", "carry-summary") {
                dismiss()
                guard let at = feed.lastWholeTurn,
                    let words = feed.goOnWords(host: host, terminal: terminal, at: at, way: "continue", profile: profile)
                else { return feed.problemWithSend = String(localized: "Available after the first answer.") }
                host.openAgent(words: words)
            }
        }
    }

    @ViewBuilder private func computer(_ place: ChatCarryPlace, _ others: Bool) -> some View {
        let reading = place.profile.flatMap { profile in fleet.on(place.installation)?.plans[profile.id] }
        Section {
            if let look {
                says(
                    ChatCarryWords.computer(
                        place, look, reading: reading, tokens: feed.tokensHeld, works: feed.busy && !feed.planStands))
            } else {
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Looking at what goes along…").foregroundStyle(Ink.secondary)
                }
            }
        }
        if let look, let tick = ChatCarryWords.tick(look, stopped: feed.planStands) {
            Section {
                Toggle(isOn: $ticked) { Text(verbatim: tick) }.toggleStyle(GreenSwitch())
                    .accessibilityIdentifier("carry-tick")
            }
        }
        Section {
            button("Continue", "carry-continue", main: true) {
                guard let look, look.why == nil else { return }
                dismiss()
                let keys = ChatCarryWords.keys(look)
                fleet.carry(
                    feed, in: terminal, to: place, private: ticked ? keys : [],
                    go: ticked && keys.isEmpty && feed.planStands)
            }
            .disabled(look == nil || look?.why != nil)
            if others { button("Another Computer…", "carry-others") { feed.sheet = .carry(.computers) } }
        }
        .task(id: place.id) {
            guard look == nil else { return }
            do {
                guard let bridge = fleet.computers.first(where: { $0.id == place.asks && $0.canInteract })?.bridge
                else { return look = .cannot(Fleet.noWay(to: place.title)) }
                look = try await bridge.looked(place.order(of: terminal.id))
            } catch is CancellationError {
            } catch {
                look = .cannot(ResumeCopy.message(error))
            }
        }
    }

    @ViewBuilder private var computers: some View {
        let places = fleet.carryPlaces(for: feed, on: host, in: terminal)
        Section {
            ForEach(places) { place in
                Button {
                    feed.sheet = .carry(.computer(place, others: false))
                } label: {
                    HStack {
                        Text(verbatim: place.called)
                        Spacer(minLength: 8)
                        Text(verbatim: ChatCarryItems.end(of: place, in: fleet) ?? "").foregroundStyle(Ink.secondary)
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain).disabled(!place.online)
            }
            if places.isEmpty {
                Text("No other computer is connected here. Add one in Computers and Phones.")
                    .foregroundStyle(Ink.secondary)
            }
        }
    }
}

/// The rows of the chat's menu: its other accounts, then the other computers. Of several each in a menu
/// of its own.
struct ChatCarryItems: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(Fleet.self) private var fleet

    static func end(of place: ChatCarryPlace, in fleet: Fleet) -> String? {
        guard place.online else { return String(localized: "Not connected") }
        return place.profile.flatMap { ChatCarryWords.left(fleet.on(place.installation)?.plans[$0.id]) }
    }

    var body: some View {
        let accounts = feed.accounts(on: host, in: terminal)
        let places = feed.isLeaving ? [] : fleet.carryPlaces(for: feed, on: host, in: terminal)
        let works = feed.busy && !feed.planStands
        if accounts.count == 1 {
            row("Continue as \(name(accounts[0]))…", accounts[0], works)
        } else if !accounts.isEmpty {
            Menu("Continue as", systemImage: "person.crop.circle") {
                ForEach(accounts) { row("\(name($0))…", $0, works) }
            }
        }
        if places.count == 1 {
            row("Continue on \(places[0].called)…", places[0])
        } else if !places.isEmpty {
            Menu("Continue on", systemImage: "desktopcomputer") {
                ForEach(places) { row("\($0.called)…", $0) }
            }
        }
    }

    private func name(_ profile: AgentProfile) -> String { profile.name.nilIfEmpty ?? profile.title }

    private func row(_ title: LocalizedStringKey, _ profile: AgentProfile, _ works: Bool) -> some View {
        Button {
            feed.sheet = .carry(.account(profile.id, limit: false))
        } label: {
            Label(title, systemImage: "person.crop.circle")
            if works {
                Text("Once it has stopped")
            } else if let left = ChatCarryWords.left(host.plans[profile.id]) {
                Text(verbatim: left)
            }
        }
        .disabled(works || feed.isLeaving).accessibilityIdentifier("chat-menu-as-" + profile.id)
    }

    private func row(_ title: LocalizedStringKey, _ place: ChatCarryPlace) -> some View {
        Button {
            feed.sheet = .carry(.computer(place, others: false))
        } label: {
            Label(title, systemImage: "desktopcomputer")
            if let end = Self.end(of: place, in: fleet) { Text(verbatim: end) }
        }
        .disabled(!place.online).accessibilityIdentifier("chat-menu-on-" + place.to)
    }
}

/// The line over the field: how far it is on its way, or where it goes on.
struct ChatCarryLine: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Group {
            if let carrying = feed.carrying {
                line(carrying.words(agent: feed.agentName)) {
                    ForEach(Array(carrying.does.enumerated()), id: \.offset) { _, does in
                        Button(Self.title(does)) {
                            feed.does(does, of: carrying, places: fleet.carryPlaces(for: feed, on: host, in: terminal))
                        }
                        .accessibilityIdentifier("carry-does-\(does)")
                    }
                }
            } else if let to = feed.moving.leaving {
                line(String(localized: "On its way to \(to)…")) {}
            } else if let carried = feed.carried {
                line(
                    (carried.isComputer
                        ? String(localized: "Continues on \(carried.to).") : String(localized: "Goes on as \(carried.to)."))
                        + (carried.said.isEmpty ? "" : " " + ChatWords.local(carried.said))
                ) {
                    Button("Open") { fleet.openCarried(feed, in: terminal, on: host) }
                        .accessibilityIdentifier("carried-open")
                }
            }
        }
    }

    private static func title(_ does: ChatCarrying.Does) -> LocalizedStringKey {
        switch does {
        case .open: "Open"
        case .stay: "Keep It Here"
        case .again: "Try Again"
        case .notNow: "Not Now"
        case .choose: "Continue…"
        }
    }

    private func line(_ words: String, @ViewBuilder _ buttons: () -> some View) -> some View {
        let ways = HStack(spacing: 18) { buttons() }
            .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue).fixedSize()
        let text = Text(verbatim: words).font(.subheadline.weight(.medium)).accessibilityIdentifier("chat-carry-line")
        // Beside the words while those need one line, else under them.
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: Measure.gap) {
                text.lineLimit(1).fixedSize()
                Spacer(minLength: 6)
                ways
            }
            VStack(alignment: .leading, spacing: 6) {
                text.fixedSize(horizontal: false, vertical: true)
                ways.frame(maxWidth: .infinity, alignment: .trailing)
            }
        }
        .padding(.horizontal, Measure.inset).padding(.vertical, 8).frame(minHeight: Measure.line)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
    }
}

/// Before the first thing is sent in one that goes on elsewhere. What is written stays in the field. And
/// whoever waited for it to open on another computer goes there.
struct ChatSendHereQuestion: ViewModifier {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(Fleet.self) private var fleet

    func body(content: Content) -> some View {
        content.alert(
            Text("Send it here?"),
            isPresented: Binding(get: { feed.moving.sends != nil }, set: { if !$0 { feed.moving.sends = nil } }),
            presenting: feed.moving.sends
        ) { after in
            Button("Send Here") {
                feed.moving.here = feed.carried?.at
                if let chat = terminal.conversation { feed.sendField(after: after, chat: chat) }
            }
            Button("Open the Other") { fleet.openCarried(feed, in: terminal, on: host) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            if let carried = feed.carried {
                Text(
                    carried.isComputer
                        ? "This conversation continues on \(carried.to). What you send here goes on from here alone: the other one does not hear of it."
                        : "This conversation goes on as \(carried.to). What you send here goes on from here alone: the other one does not hear of it."
                )
            }
        }
        // The line over the field comes with it: what is there all the while hears of it.
        .onChange(of: feed.moving.arrived) { _, place in
            guard let place else { return }
            feed.moving.arrived = nil
            fleet.arrived(feed, in: terminal, on: place)
        }
    }
}
