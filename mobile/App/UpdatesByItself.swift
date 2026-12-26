import MoonshipBridge
import SwiftUI

// The foot of a computer's card on Updates: what Moonship gives to its agents,
// and whether new versions come there by themselves.

/// Moonship in the agents of a computer: which of them have it, and one press
/// that sets it up. From then on it is renewed with Moonship.
struct SetupRow: View {
    let host: Computer
    let setup: MoonshipSetup
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let updates = fleet.morePlace.updates
        let able = updates.setsUp(host)
        let large = type.isAccessibilitySize
        let layout =
            large
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            if !large { FootSign(symbol: "wrench.adjustable") }
            VStack(alignment: .leading, spacing: 2) {
                Text("Moonship in Your Agents")
                ForEach(Array(SetupWords.lines(setup, on: host, able: able).enumerated()), id: \.offset) { _, line in
                    Text(verbatim: line.words).font(.subheadline).foregroundStyle(line.ink)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .accessibilityElement(children: .combine)
            if !large { Spacer(minLength: 0) }
            if able, !setup.orders.isEmpty {
                Button {
                    Task { if let why = await updates.setUp(host) { fleet.morePlace.say(why) } }
                } label: {
                    Text("Set Up").fixedSize()
                }
                .rowDeed()
                .disabled(!host.online || updates.pressed.contains(Updates.key("setup", on: host)))
                .accessibilityIdentifier("agents-set-up")
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("agents-setup-" + host.profile.name)
    }
}

/// Whether a computer installs new versions by itself, and what it does else.
struct ByItselfRow: View {
    let host: Computer
    let itself: ByItself
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let place = fleet.morePlace
        let on = Binding {
            itself.on
        } set: { on in
            Task { if let why = await place.updates.bring(byItself: on, on: host) { place.say(why) } }
        }
        HStack(spacing: 12) {
            if !type.isAccessibilitySize { FootSign(symbol: "arrow.triangle.2.circlepath") }
            Toggle(isOn: on) {
                Text("Update by Itself")
                Text(verbatim: UpdateWords.says(itself)).foregroundStyle(Ink.secondary)
            }
            .toggleStyle(GreenSwitch()).disabled(!host.online)
            .accessibilityIdentifier("update-by-itself-" + host.profile.name)
        }
        .padding(.vertical, 2)
    }
}

/// In the column where the things above have their marks.
private struct FootSign: View {
    let symbol: String

    var body: some View {
        Image(systemName: symbol).foregroundStyle(Ink.secondary).frame(width: 26).accessibilityHidden(true)
    }
}

extension View {
    /// What can be done about one row of a card.
    func rowDeed() -> some View {
        buttonStyle(.bordered).buttonBorderShape(.capsule).font(.subheadline.weight(.medium))
    }
}

extension UpdateWords {
    /// What a computer does of itself about new versions.
    static func says(_ itself: ByItself, bundle: Bundle = .main) -> String {
        switch (itself.moonship, itself.agents) {
        case (.install, .install):
            String(localized: "New versions of Moonship and your agents install by themselves.", bundle: bundle)
        case (.install, _): String(localized: "Only new versions of Moonship install by themselves.", bundle: bundle)
        case (_, .install): String(localized: "Only new versions of your agents install by themselves.", bundle: bundle)
        case (.off, .off): String(localized: "Nothing looks for new versions here.", bundle: bundle)
        default: String(localized: "You are told of new versions, and install them yourself.", bundle: bundle)
        }
    }
}

/// How Moonship stands in the agents of a computer, in words.
@MainActor enum SetupWords {
    /// `able`: it can be set up from here.
    static func lines(
        _ setup: MoonshipSetup, on host: Computer, able: Bool = true, words: ChatWords = .shared, bundle: Bundle = .main
    ) -> [UpdateWords.Line] {
        func names(_ states: MoonshipSetup.State...) -> String? {
            let names = Self.names(setup.rows.filter { states.contains($0.state) }.map(\.id), of: setup, on: host)
            return names.isEmpty ? nil : names.formatted(.list(type: .and))
        }
        var lines = [UpdateWords.Line]()
        if let lacks = names(.never, .gone) {
            if setup.ids(.never, .gone).count < setup.rows.count {
                lines.append(.init(words: String(localized: "Not set up in \(lacks).", bundle: bundle)))
            } else {
                lines.append(.init(words: String(localized: "Not set up yet.", bundle: bundle)))
                let what = String(
                    localized: "Your agents learn to ask each other, open pages and run servers through Moonship.",
                    bundle: bundle)
                lines.append(.init(words: what))
            }
            if !able {
                let first = String(
                    localized: "It can be set up from here once its Moonship is updated.", bundle: bundle)
                lines.append(.init(words: first))
            }
        }
        for row in setup.rows where row.state == .cannot {
            let name = Self.names([row.id], of: setup, on: host).first ?? row.id
            let why = words.sentences(row.why)
            let line = String(localized: "It could not be set up in \(name): \(why)", bundle: bundle)
            if !lines.contains(where: { $0.words == line }) { lines.append(.init(words: line, ink: Ink.failedText)) }
        }
        if let changed = names(.changed) {
            lines.append(.init(words: String(localized: "Changed by you in \(changed).", bundle: bundle)))
        }
        if names(.asks) != nil {
            let asks = String(
                localized: "Codex asks once whether Moonship’s hook may run: say yes in its next session.",
                bundle: bundle)
            lines.append(.init(words: asks))
        }
        if lines.isEmpty, let set = names(.set) {
            lines.append(.init(words: String(localized: "Set up in \(set).", bundle: bundle)))
        }
        return lines
    }

    /// These profiles by their agents, each once; where another profile of an
    /// agent stands otherwise, by their own names.
    private static func names(_ ids: [String], of setup: MoonshipSetup, on host: Computer) -> [String] {
        func agent(_ id: String) -> Substring { id.prefix { $0 != "@" } }
        var names = [String]()
        for id in ids {
            let whole = setup.rows.allSatisfy { agent($0.id) != agent(id) || ids.contains($0.id) }
            let own = whole ? nil : host.projects.known.first { $0.id == id }?.title
            let name = own ?? AgentName.title(String(agent(id)))
            if !names.contains(name) { names.append(name) }
        }
        return names
    }
}
