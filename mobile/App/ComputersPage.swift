import MoonshipBridge
import SwiftUI

/// The computers: each with how it stands, what it asks of the person where
/// it asks for something, and its page. A new one is added from the bar.
struct ComputersPage: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.morePages) private var pages

    private var unreached: [Computer] { fleet.computers.filter { ComputerStand($0).unreached } }

    var body: some View {
        List {
            if !fleet.computers.isEmpty {
                Section { ForEach(fleet.computers) { row($0) } }
            }
            if !unreached.isEmpty {
                // Its long word stays whole at the largest sizes.
                Section { why.lineLimit(2).minimumScaleFactor(0.7).accessibilityIdentifier("why-not-connected") }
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
                name: host.profile.name, account: fleet.needsAccount(host) ? host.profile.accountLabel : nil,
                stand: stand
            ) { act(stand.need, on: host) }
        }
        .accessibilityIdentifier("computer-" + host.profile.name)
    }

    /// Does what its row offers. How it goes is said in the row itself.
    private func act(_ need: ComputerStand.Need, on host: Computer) {
        switch need {
        case .nothing: break
        case .connect, .signIn: fleet.connectHere(host)
        case .verify, .review: pages?.open(.computer(host.id))
        }
    }
}

/// A computer's row: what it is, its name, how it stands, and by name the one
/// thing it needs. Its account stands under a name that another has too.
private struct ComputerRow: View {
    let name: String
    let account: String?
    let stand: ComputerStand
    let act: () -> Void
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let large = type.isAccessibilitySize
        let layout =
            large
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            if !large {
                Image(systemName: ComputerStand.symbol(name)).foregroundStyle(Ink.secondary).frame(width: 26)
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: name).lineLimit(2)
                if let account {
                    Text(verbatim: account).font(.subheadline).foregroundStyle(Ink.secondary)
                        .lineLimit(large ? nil : 1).truncationMode(.middle)
                }
                StandLine(
                    dot: stand.dot, words: stand.stopped ?? stand.words,
                    ink: stand.asks ? Ink.waitingText : Ink.secondary
                )
                .font(.subheadline).lineLimit(large ? nil : 2)
            }
            if !large { Spacer(minLength: 4) }
            if let title = stand.need.title {
                Button(action: act) { Text(title).fixedSize() }
                    .buttonStyle(.bordered).buttonBorderShape(.capsule).font(.subheadline.weight(.medium))
                    .accessibilityIdentifier("computer-act")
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
        /// Its identity, or that its Terminals are new, is looked at first.
        case verify, review

        var title: LocalizedStringKey? {
            switch self {
            case .nothing: nil
            case .connect: "Connect"
            case .signIn: "Sign In"
            case .verify: "Verify"
            case .review: "Review"
            }
        }
    }

    let words: String
    /// The same beside a row's name, where there is room for a word or two.
    var short: String {
        switch need {
        case .verify: String(localized: "Not verified")
        case .review: String(localized: "Restarted")
        default: words
        }
    }
    let need: Need
    /// It is connected.
    let on: Bool
    /// It was tried and is not reached: its pages say why.
    let unreached: Bool
    /// What stopped it, in a sentence: trying again may not mend that alone.
    let stopped: String?

    /// It waits for the person before it can be connected.
    var asks: Bool { [.signIn, .verify, .review].contains(need) || stopped != nil }
    var dot: Color { on ? Ink.done : asks ? Ink.waiting : Ink.tertiary }

    @MainActor init(_ host: Computer, version: String? = nil) {
        self.init(
            host.state, mode: host.profile.mode, version: version, phone: Self.phone,
            // Its catalog is here and says nothing of work: it is an older one.
            older: host.projects.catalog != nil && !host.doesWork || host.projects.older)
    }

    init(_ state: ConnectionState, mode: ConnectionMode, version: String?, phone: String, older: Bool) {
        on = state == .online
        unreached = if case .stopped = state { true } else { state == .suspended }
        stopped = if case .stopped(let why) = state { Self.sentence(why) } else { nil }
        switch state {
        case .online:
            need = .nothing
            let connected = String(localized: "Connected")
            words =
                Self.runs(mode: mode, version: version, phone: phone, older: older).map { connected + " · " + $0 }
                ?? connected
        case .dialing:
            need = .nothing
            words = String(localized: "Connecting")
        case .idle:
            need = .connect
            words = String(localized: "Not connected")
        case .suspended, .stopped:
            need = .connect
            words = stopped == nil ? String(localized: "Offline") : String(localized: "Not connected")
        case .login:
            need = .signIn
            words = String(localized: "Sign-in needed")
        case .verify:
            need = .verify
            words = String(localized: "Its identity is not verified")
        case .replaced:
            need = .review
            words = String(localized: "Restarted: its Terminals are new")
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
    static func symbol(_ name: String) -> String {
        ["book", "laptop"].contains { name.localizedCaseInsensitiveContains($0) } ? "laptopcomputer" : "desktopcomputer"
    }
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

/// "Add Computer": the ways to reach one, in one place.
struct AddComputer: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Menu("Add Computer", systemImage: "plus") {
            Button("Scan a Code", systemImage: "qrcode.viewfinder") { fleet.panel = .pairing }
                .accessibilityIdentifier("computer-pair")
            Button("Enter a Code", systemImage: "keyboard") { fleet.panel = .pairingCode }
            Button("Find One Nearby", systemImage: "dot.radiowaves.left.and.right") { fleet.panel = .discover }
                .accessibilityIdentifier("discover-computers")
            Button("Enter an Address (SSH)", systemImage: "network") { fleet.panel = .computer(nil) }
        }
        .accessibilityIdentifier("add-computer")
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
        switch ComputerStand(host).need {
        case .connect, .signIn: true
        case .nothing: host.state == .dialing
        case .verify, .review: again
        }
    }

    @Environment(Fleet.self) private var fleet
    @Environment(\.morePages) private var pages

    var body: some View {
        switch ComputerStand(host).need {
        case .connect: connect(busy: false)
        case .nothing: if host.state == .dialing { connect(busy: true) }
        case .signIn: MainAction("Sign In") { fleet.connectHere(host) }.accessibilityIdentifier("computer-sign-in")
        // Its page asks: there the answers stand under the question.
        case .verify, .review:
            if again {
                MainAction(ComputerStand(host).need == .verify ? "Verify…" : "Review…") {
                    pages?.open(.computer(host.id))
                }
                .accessibilityIdentifier("computer-answer")
            }
        }
    }

    private func connect(busy: Bool) -> some View {
        MainAction(again ? "Try Again" : "Connect", busy: busy) { fleet.connectHere(host) }
            .accessibilityIdentifier("computer-connect")
    }
}
