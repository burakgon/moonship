import MoonshipBridge
import SwiftUI

/// The computers: each with how it stands, what it asks of the person where it
/// asks for something, and its page; those that they have for this phone; and
/// this phone by the name that they show. A new one is added from the bar.
struct ComputersPage: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.morePages) private var pages

    private var unreached: [Computer] { fleet.computers.filter { ComputerStand($0).unreached } }

    var body: some View {
        List {
            if fleet.delivered != nil {
                Section { DeliveredLine().listRowInsets(EdgeInsets()).listRowBackground(Color.clear) }
            }
            if !fleet.computers.isEmpty { Section { ForEach(fleet.computers) { row($0) } } }
            if !unreached.isEmpty {
                // Its long word stays whole at the largest sizes.
                Section { why.lineLimit(2).minimumScaleFactor(0.7).accessibilityIdentifier("why-not-connected") }
            }
            if !fleet.offers.isEmpty { Section { offered } }
            if !fleet.computers.isEmpty {
                Section {
                    phone
                } footer: {
                    Text("Your computers show this name.")
                }
            }
        }
        .accessibilityIdentifier("computers-page")
        .overlay {
            if fleet.computers.isEmpty {
                CardsGround()
                ContentUnavailableView(
                    "No computers", systemImage: MoreRow.computers.symbol,
                    description: Text("Add the one your agents run on: Moonship there shows a code to scan.")
                        .foregroundStyle(Ink.secondary))
            }
        }
        .navigationTitle("Computers").navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .topBarTrailing) { AddComputer() } }
        .asksDeviceName(of: .phone)
    }

    /// This phone, by its name. A press gives it another.
    private var phone: some View {
        let own = ThisPhone.shared
        return Button {
            fleet.askName(of: .phone)
        } label: {
            WayRow(name: own.kind == .tablet ? "This iPad" : "This iPhone") {
                Text(verbatim: own.name).lineLimit(1).truncationMode(.middle)
            }
        }
        .buttonStyle(.plain).accessibilityIdentifier("phone-name")
    }

    /// What the computers have for this phone: one comes by itself, or all of
    /// them with one press. While the one that has them is away none does.
    @ViewBuilder private var offered: some View {
        let ready = fleet.offers.filter(\.ready)
        let count = ready.reduce(0) { $0 + $1.rows.count }
        let comes = ready.contains(where: \.comes)
        ForEach(fleet.offers, id: \.host.id) { offer in
            ForEach(offer.rows, id: \.name) { row in
                ComputerRow(
                    name: row.title, symbol: row.kind.symbol, title: offer.ready ? "Add" : nil,
                    said: "Add \(row.title)", tag: "add-" + row.name, busy: offer.host.neighbours.comes(row.name)
                ) {
                    fleet.use(offer, only: row)
                } line: {
                    Text("\(offer.host.profile.name) is connected with it").foregroundStyle(Ink.secondary)
                }
            }
        }
        if count > 1 {
            Button("Add All \(count)") { for offer in ready { fleet.use(offer) } }
                .foregroundStyle(comes ? Ink.secondary : Brand.blue)
                .disabled(comes).accessibilityIdentifier("add-all")
        }
    }

    /// Why one is not reached; where that is so of several, first which.
    @ViewBuilder private var why: some View {
        if unreached.count == 1, let host = unreached.first {
            NavigationLink("Why Can’t I Connect?", value: MoreRoute.why(host.id))
        } else {
            Menu {
                ForEach(unreached) { host in
                    Button {
                        pages?.open(.why(host.id))
                    } label: {
                        Text(verbatim: fleet.computerName(host))
                    }
                }
            } label: {
                WayRow(name: "Why Can’t I Connect?", sign: "chevron.up.chevron.down") {}
            }
        }
    }

    private func row(_ host: Computer) -> some View {
        let stand = ComputerStand(host, version: fleet.morePlace.versions[host.id])
        return NavigationLink(value: MoreRoute.computer(host.id)) {
            ComputerRow(
                name: host.profile.name, symbol: host.profile.device.symbol,
                // The way to one that is reached through another stands in its line.
                account: fleet.needsAccount(host) && host.profile.byItself ? host.profile.accountLabel : nil,
                title: stand.need.title
            ) {
                act(stand.need, on: host)
            } line: {
                let words = fleet.waiting(on: host) ?? stand.line(through: host.throughName)
                StandLine(dot: stand.dot, words: words, ink: stand.asks ? Ink.waitingText : Ink.secondary)
                    // Its dot says that it is connected where the words do not.
                    .accessibilityElement().accessibilityLabel(Text(verbatim: stand.said(words)))
            }
        }
        .accessibilityIdentifier("computer-" + host.profile.name)
    }

    /// Does what its row offers. How it goes is said in the row itself.
    private func act(_ need: ComputerStand.Need, on host: Computer) {
        switch need {
        case .nothing: break
        case .connect, .signIn, .again: fleet.connectHere(host)
        // Asked by the computer in between where this one waits for that.
        case .look, .verify, .review: pages?.open(.computer((host.waitsFor ?? host).id))
        }
    }
}

/// A computer's row: what it is, its name, how it stands, and by name the one
/// thing it needs. Its account stands under a name that another has too.
private struct ComputerRow<Line: View>: View {
    let name: String
    let symbol: String
    var account: String?
    /// What can be done with it.
    let title: LocalizedStringKey?
    /// The same aloud, where the name of the row is not read with it.
    var said: LocalizedStringKey?
    var tag = "computer-act"
    /// That is being done: a ring turns in its place.
    var busy = false
    let act: () -> Void
    @ViewBuilder let line: Line
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let large = type.isAccessibilitySize
        let layout =
            large
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            if !large {
                Image(systemName: symbol).foregroundStyle(Ink.secondary).frame(width: 26)
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: name).lineLimit(2)
                if let account {
                    Text(verbatim: account).font(.subheadline).foregroundStyle(Ink.secondary)
                        .lineLimit(large ? nil : 1).truncationMode(.middle)
                }
                // Whole: that others are reached through one that is away stands at its end.
                line.font(.subheadline)
            }
            if !large { Spacer(minLength: 4) }
            if busy {
                ProgressView().controlSize(.small).accessibilityLabel("Connecting")
            } else if let title {
                Button(action: act) { Text(title).fixedSize() }
                    .buttonStyle(.bordered).buttonBorderShape(.capsule).font(.subheadline.weight(.medium))
                    .accessibilityLabel(Text(said ?? title)).accessibilityIdentifier(tag)
            }
        }
        .accessibilityElement(children: .contain)
    }
}

/// How a computer stands, in the few words of its row, and what it needs of
/// the person. Its words name what it runs: Moonship's version, or the
/// program its sessions are kept with.
struct ComputerStand: Equatable {
    enum Need: Equatable {
        /// It is connected, or on its way.
        case nothing
        case connect
        case signIn
        /// It no longer knows this phone: whether it is to, a person says.
        case again
        /// Another computer answers in its place: its page has what mends that.
        case look
        /// Whether it is the person's own is asked, or that its Terminals are
        /// new is looked at, before anything else.
        case verify, review

        var title: LocalizedStringKey? {
            switch self {
            case .nothing: nil
            case .connect: "Connect"
            case .signIn: "Sign In"
            case .again: "Connect Again"
            case .look: "Review"
            // Its page asks: the answers stand under the question there.
            case .verify, .review: "Review…"
            }
        }
    }

    let words: String
    /// The same beside a row's name, where there is room for a word or two.
    var short: String {
        switch need {
        case .verify, .again, .look: String(localized: "Not connected")
        default: words
        }
    }
    let need: Need
    /// It is connected, and knows this phone.
    let on: Bool
    /// It is on its way, or is told that a person wants it to know this phone.
    let comes: Bool
    /// It waits for the computer that it is reached through: what that one
    /// needs is what it needs, and nothing is the matter with it.
    let waits: Bool
    /// It was tried and is not reached: its pages say why.
    let unreached: Bool
    /// What stopped it, in a sentence: trying again may not mend that alone.
    let stopped: String?
    /// What it runs, once it is connected.
    let runs: String?

    /// What is the matter with it itself, where to connect it once more would
    /// not mend that.
    var matter: String? { !waits && (need == .again || need == .look) ? words : nil }
    /// It waits for the person before it can be connected.
    var asks: Bool { !waits && (![.nothing, .connect].contains(need) || stopped != nil) }
    /// One that no longer knows this phone stands as one that is not connected.
    var dot: Color { on ? Ink.done : asks && need != .again ? Ink.waiting : Ink.tertiary }

    /// The line of its row. The `way` to one that is reached through another
    /// computer stands first; while that one is not there it says it all.
    func line(through way: String?) -> String {
        guard let way else { return stopped ?? words }
        guard !waits else { return way }
        return [way, on ? runs : stopped ?? words].compactMap { $0 }.joined(separator: " · ")
    }

    /// The same for VoiceOver, which sees no dot.
    func said(_ line: String) -> String {
        let connected = String(localized: "Connected")
        return on && !line.hasPrefix(connected) ? connected + ", " + line : line
    }

    @MainActor init(_ host: Computer, version: String? = nil) {
        self.init(
            host.state, mode: host.profile.mode, version: version, phone: Self.phone,
            // Its catalog is here and says nothing of work: it is an older one.
            older: host.projects.catalog != nil && !host.doesWork || host.projects.older,
            forgot: host.forgot, joins: host.neighbours.joining, otherAt: host.otherAt,
            between: host.waitsFor.map { ComputerStand($0) })
    }

    /// `forgot`: it no longer knows this phone; `joins`: it is told that it is
    /// to again. `otherAt`: where another computer answers in its place.
    /// `between`: how the computer stands that this one is reached through and
    /// that is not connected.
    init(
        _ state: ConnectionState, mode: ConnectionMode, version: String?, phone: String, older: Bool,
        forgot: Bool = false, joins: Bool = false, otherAt: String? = nil, between: ComputerStand? = nil
    ) {
        on = state == .online && !forgot
        if let between, state == .suspended || state == .dialing {
            (waits, comes) = (true, between.comes)
            (need, unreached, stopped, runs) = (between.need, false, nil, nil)
            words = comes ? String(localized: "Connecting") : String(localized: "Not connected")
            return
        }
        waits = false
        if forgot {
            comes = joins
            (need, unreached, stopped, runs) = (joins ? .nothing : .again, false, nil, nil)
            words = joins ? String(localized: "Connecting") : String(localized: "No longer knows this phone")
            return
        }
        comes = state == .dialing
        if let otherAt {
            (need, unreached, stopped, runs) = (.look, false, nil, nil)
            words = String(localized: "Another computer answers at \(otherAt)")
            return
        }
        unreached = if case .stopped = state { true } else { state == .suspended }
        stopped = if case .stopped(let why) = state { Self.sentence(why) } else { nil }
        runs = on ? Self.runs(mode: mode, version: version, phone: phone, older: older) : nil
        switch state {
        case .online:
            need = .nothing
            let connected = String(localized: "Connected")
            words = runs.map { connected + " · " + $0 } ?? connected
        case .dialing:
            need = .nothing
            words = String(localized: "Connecting")
        case .idle, .suspended, .stopped:
            need = .connect
            words = String(localized: "Not connected")
        case .login:
            need = .signIn
            words = String(localized: "Sign-in needed")
        case .verify:
            need = .verify
            words = String(localized: "Is this your computer?")
        case .replaced:
            need = .review
            words = String(localized: "Moonship restarted")
        }
    }

    /// Its Moonship by version, and whether that should be updated, or the
    /// name of what it runs instead; nil until its Moonship has told.
    static func runs(mode: ConnectionMode, version: String?, phone: String, older: Bool) -> String? {
        guard mode == .moonship else { return mode.rawValue }
        guard let version else { return older ? String(localized: "should be updated") : nil }
        return ComputerVersion.older(version, than: phone)
            ? version + " · " + String(localized: "should be updated") : "Moonship " + version
    }

    /// The first sentence of some words, as a row says it; nil where there is none.
    static func sentence(_ words: String) -> String? {
        var first: String?
        words.enumerateSubstrings(in: words.startIndex..., options: [.bySentences, .localized]) { found, _, _, stop in
            first = found?.trimmingCharacters(in: .whitespacesAndNewlines)
            stop = first?.isEmpty == false
        }
        guard let first, !first.isEmpty else { return nil }
        return first.hasSuffix(".") ? String(first.dropLast()) : first
    }

    /// The version of this app.
    static var phone: String { Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "" }

    /// A computer is drawn as what its name says it is.
    static func symbol(_ name: String) -> String { NetworkAnswer.Kind(called: name).symbol }
}

extension Computer {
    /// Why it is not connected: what stopped it, else what the last try met.
    var why: String? {
        if case .stopped(let why) = state, !why.isEmpty { return why }
        return detail
    }
}

/// Which of two versions, each of three numbers, is the older.
enum ComputerVersion {
    static func older(_ one: String, than other: String) -> Bool {
        func numbers(_ text: String) -> [Int]? {
            let parts = text.split(separator: ".").map { Int($0) }
            guard parts.count == 3, parts.allSatisfy({ $0 != nil }) else { return nil }
            return parts.compactMap { $0 }
        }
        guard let a = numbers(one), let b = numbers(other) else { return false }
        return a.lexicographicallyPrecedes(b)
    }
}

/// "Add a Computer": the four ways, in one place.
struct AddComputer: View {
    var body: some View {
        Menu("Add a Computer", systemImage: "plus") { AddWays() }.accessibilityIdentifier("add-computer")
    }
}

/// The way on with a computer that is not connected, at the foot of its own
/// pages: one action, which stays and turns while it is being reached.
struct ComputerFoot: View {
    let host: Computer
    /// The page is about why it does not connect.
    var again = false

    /// Whether there is a way on to offer: then its page stands alone on a
    /// narrow screen.
    static func acts(on host: Computer, again: Bool = false) -> Bool {
        let stand = ComputerStand(host)
        return switch stand.need {
        case .connect, .signIn, .again, .look: true
        case .nothing: stand.comes
        case .verify, .review: again || stand.waits
        }
    }

    @Environment(Fleet.self) private var fleet
    @Environment(\.morePages) private var pages

    var body: some View {
        let stand = ComputerStand(host)
        switch stand.need {
        case .connect: connect(busy: false)
        case .nothing: if stand.comes { connect(busy: true) }
        case .signIn: MainAction("Sign In") { fleet.connectHere(host) }.accessibilityIdentifier("computer-sign-in")
        case .again:
            MainAction("Connect Again") { fleet.connectHere(host) }.accessibilityIdentifier("computer-again")
        // Its address may be right again: another one had it for a while.
        case .look where !stand.waits:
            MainAction("Try Again") { fleet.connectHere(host) }.accessibilityIdentifier("computer-connect")
        case .look, .verify, .review:
            // Its own page asks; that of one that waits for it leads there.
            if again || stand.waits, let title = stand.need.title {
                MainAction(title) { pages?.open(.computer((host.waitsFor ?? host).id)) }
                    .accessibilityIdentifier("computer-answer")
            }
        }
    }

    private func connect(busy: Bool) -> some View {
        MainAction(host.forgot ? "Connect Again" : again ? "Try Again" : "Connect", busy: busy) {
            fleet.connectHere(host)
        }
        .accessibilityIdentifier("computer-connect")
    }
}
