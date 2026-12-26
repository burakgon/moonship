import MoonshipBridge
import MoonshipLink
import SwiftUI
import UniformTypeIdentifiers

/// The computers of a Tailscale network, as one that is connected here lists
/// them: while the phone is not signed in there itself (PhoneTailnet).
@MainActor @Observable
final class Tailnet {
    /// A saved computer answered by the key it is known by.
    private struct Answer: Sendable {
        let peer: String
        let route: DirectDestination
    }

    /// Nil until one was read.
    private(set) var list: [TailComputer]?
    private(set) var loading = false
    private(set) var failure: String?
    /// The computer that the list is of.
    private(set) var origin: UUID?
    private var answers = [UUID: Answer]()
    @ObservationIgnored private var request: Task<Void, Never>?

    /// The computers that can be asked, those in reach first.
    static func sources(in fleet: Fleet) -> [Computer] {
        let available = fleet.computers.filter(\.canInspectServices)
        return available.filter(\.canInteract) + available.filter { !$0.canInteract }
    }

    /// What is being read is given up; what was read stays.
    func stop() {
        request?.cancel()
        (request, loading) = (nil, false)
    }

    /// Whether this one is known to answer for itself: by a session that is
    /// signed in, or by a check with the key it was paired with.
    func verified(_ item: TailComputer, in fleet: Fleet) -> Bool {
        guard let origin else { return false }
        return Self.sources(in: fleet).contains { host in
            if Self.reached(item, by: host, origin: origin) { return true }
            guard let answer = answers[host.id] else { return false }
            return answer.peer == item.id && host.pairedDestinations.contains(answer.route)
        }
    }

    /// It is connected here: its session is signed in.
    private static func reached(_ item: TailComputer, by host: Computer, origin: UUID) -> Bool {
        host.canInspectServices
            && (item.source && origin == host.id || host.canInteract && item.matches(host.address))
    }

    func read(from source: Computer, in fleet: Fleet) {
        #if DEBUG && targetEnvironment(simulator)
            if let sample = Self.sample(of: source) {
                stop()
                (list, origin, failure) = (sample, source.id, nil)
                return
            }
        #endif
        begin(source.id) { [weak self, weak source, weak fleet] in
            guard let self, let source, let fleet else { return }
            let peers = try await ComputerDirectory.online(through: source)
            try Task.checkCancellation()
            (list, origin, loading) = (peers, source.id, false)
            await check(peers, of: source, in: fleet)
        }
    }

    private func begin(_ next: UUID, _ work: @escaping @MainActor () async throws -> Void) {
        stop()
        // The same one's list stays in sight until it is read again.
        if next != origin { (list, origin, answers) = (nil, nil, [:]) }
        (loading, failure) = (true, nil)
        request = Task { [weak self] in
            do { try await work() } catch {
                guard !Task.isCancelled, let self else { return }
                loading = false
                failure = String(localized: "Its list could not be read. Tailscale must be running on that computer.")
            }
        }
    }

    #if DEBUG && targetEnvironment(simulator)
        /// The computers of `-MoonshipTestNearby` as `source` lists them, itself
        /// first; `+` before one that announces its SSH key.
        private static func sample(of source: Computer) -> [TailComputer]? {
            guard let names = Nearby.names else { return nil }
            func node(_ name: String, _ address: String, key: Bool) -> [String: Any] {
                [
                    "Online": true, "HostName": name, "OS": "macOS", "TailscaleIPs": [address],
                    "sshHostKeys": key ? ["key"] : [],
                ]
            }
            var peers = [String: Any]()
            for (at, name) in names.enumerated() {
                peers[String(at)] = node(
                    name.trimmingCharacters(in: CharacterSet(charactersIn: "+*")), "100.96.1.\(at + 7)",
                    key: name.hasPrefix("+"))
            }
            let own = node(source.profile.name, "100.96.0.4", key: false)
            let report: [String: Any] = ["BackendState": "Running", "Self": own, "Peer": peers]
            return (try? JSONSerialization.data(withJSONObject: report)).flatMap { try? TailComputer.online(in: $0) }
        }
    #endif

    /// Only check saved addresses for which we already hold a pinned mutual
    /// TLS pairing.
    private func check(_ peers: [TailComputer], of source: Computer, in fleet: Fleet) async {
        var targets = [(UUID, String, DirectDestination)]()
        for host in Self.sources(in: fleet) where host.id != source.id {
            for route in host.pairedDestinations {
                guard let match = peers.first(where: { !$0.source && $0.matches(route.host) }) else { continue }
                if !Self.reached(match, by: host, origin: source.id) { targets.append((host.id, match.id, route)) }
                break
            }
        }
        await withTaskGroup(of: (UUID, Answer?).self) { group in
            var active = 0
            for (id, peer, target) in targets {
                if Task.isCancelled { break }
                if active == 3, let (key, result) = await group.next() {
                    guard !Task.isCancelled else { break }
                    answers[key] = result
                    active -= 1
                }
                group.addTask {
                    guard !Task.isCancelled, (try? await target.ping()) != nil else { return (id, nil) }
                    return (id, Answer(peer: peer, route: target))
                }
                active += 1
            }
            for await (key, result) in group where !Task.isCancelled { answers[key] = result }
        }
    }
}

/// The computers that can be found from here: those that announce themselves
/// on this network, and those of a Tailscale network. It looks by itself while
/// it is in front, which is one quiet row at the end; what is found comes in
/// over that row, and nothing that is there moves.
struct NearbyStep: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @Environment(\.openURL) private var openURL
    @Environment(\.dynamicTypeSize) private var type
    @State private var nearby = Nearby()
    @State private var tailnet = Tailnet()
    @State private var verifiedOnly = false
    @State private var query = ""

    private var adding: Adding { fleet.adding }
    /// This step is in front, and the app is.
    private var front: Bool { phase == .active && !fleet.locked && adding.path.isEmpty }
    /// More than a screen of them: only then they are worth a filter.
    private var many: Bool {
        (!adding.tailscale ? nearby.offers.count : own.signedIn ? there.count : tailnet.list?.count ?? 0) > 8
    }
    /// The phone's own way into a Tailscale network, and what it finds there.
    private var own: PhoneTailnet { .shared }
    private var there: [PhoneTailnet.Stand.Computer] { own.stand.state == .on ? own.stand.computers ?? [] : [] }

    var body: some View {
        @Bindable var adding = fleet.adding
        List {
            Picker("Network", selection: $adding.tailscale) {
                Text("Local Network").tag(false)
                Text(verbatim: "Tailscale").tag(true)
            }
            .pickerStyle(.segmented).labelsHidden().accessibilityIdentifier("discovery-network")
            .nearbyRow().listRowSeparator(.hidden)
            if adding.tailscale { overTailscale } else { onNetwork }
        }
        .listStyle(.plain).clearTop().scrollContentBackground(.hidden)
        .environment(\.defaultMinListRowHeight, 1)
        .listFilter("Filter computers", text: $query, id: "discovery", enabled: many)
        .scrollDismissesKeyboard(.immediately)
        .navigationTitle(AddWay.nearby.title).navigationBarTitleDisplayMode(.inline)
        .onChange(of: front && !adding.tailscale, initial: true) { _, looks in
            if looks { nearby.start() } else { nearby.stop() }
        }
        .onChange(of: front && adding.tailscale && !own.signedIn, initial: true) { _, looks in
            if looks { readFirst() } else { tailnet.stop() }
        }
        .onChange(of: adding.tailscale) { query = "" }
        .onDisappear {
            nearby.stop()
            tailnet.stop()
        }
    }

    // MARK: On this network

    @ViewBuilder private var onNetwork: some View {
        let search = CommandSearch(query)
        ForEach(nearby.offers.filter { search.score($0.name, service($0)) != nil }) { offer in
            row(
                offer.name, offer.gone ? Text("No longer on this network") : Text(verbatim: service(offer)),
                symbol: offer.direct ? "desktopcomputer" : "terminal", busy: nearby.resolving == offer.id
            ) {
                nearby.resolve(offer) { adding.choose($0) }
            }
            .disabled(offer.gone || nearby.resolving != nil).opacity(offer.gone ? 0.5 : 1)
        }
        if let error = nearby.error {
            words(Text(verbatim: error), ink: Ink.waitingText).accessibilityIdentifier("lan-error")
        }
        if nearby.busy {
            quiet("Searching")
        } else if nearby.error != nil {
            again("Search Again", id: "lan-discover") { nearby.start() }
            again("Open Settings", id: "lan-settings") {
                if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) }
            }
        }
        if nearby.silent {
            words(
                Text(
                    "Computers that announce themselves on this network show up here. Others are reached by their address."
                ), ink: Ink.secondary)
            again("Enter an Address", id: "discovery-address") { adding.path = [.address] }
        }
    }

    private func service(_ offer: Nearby.Offer) -> String {
        offer.direct ? "Moonship" : String(localized: "You can sign in there")
    }

    // MARK: Over Tailscale

    /// Reads the list of the first computer that can be asked, once.
    private func readFirst() {
        guard tailnet.list == nil, !tailnet.loading, tailnet.failure == nil,
            let source = Tailnet.sources(in: fleet).first
        else { return }
        tailnet.read(from: source, in: fleet)
    }

    @ViewBuilder private var overTailscale: some View {
        if own.signedIn {
            ownNetwork
        } else {
            VStack(alignment: .leading, spacing: 12) {
                Text("Sign in once, and this phone reaches the computers of your network from anywhere. No VPN is needed.")
                    .font(.subheadline).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
                TailnetSignIn(main: true)
                if let failure = own.trouble {
                    Text(verbatim: failure).font(.subheadline).foregroundStyle(Ink.failedText)
                }
            }
            .nearbyRow().listRowSeparator(.hidden)
            if !Tailnet.sources(in: fleet).isEmpty { listed }
        }
    }

    /// The computers as the phone sees them itself: those that are online
    /// first.
    @ViewBuilder private var ownNetwork: some View {
        let search = CommandSearch(query)
        let rows = there.filter { search.score($0.name, $0.address) != nil }
        ForEach(rows.filter(\.online) + rows.filter { !$0.online }) { item in
            let here = fleet.computers.contains { host in
                host.profile.routes.contains { $0.host == item.address || $0.host == item.host }
            }
            let says: LocalizedStringResource = here ? "Already here" : item.online ? "Online" : "Not online"
            row(
                item.name, Text(verbatim: item.address + " · " + String(localized: says)),
                symbol: here ? "checkmark.circle" : "desktopcomputer"
            ) {
                adding.choose(.init(name: item.name, address: item.address, system: item.system ?? ""))
            }
            .opacity(item.online ? 1 : 0.5)
        }
        if own.stand.state != .on {
            if own.used, own.stand.state == .off || own.stand.state == .starting {
                quiet("Connecting")
            } else {
                VStack(alignment: .leading, spacing: 12) { TailnetAway() }
                    .font(.subheadline).nearbyRow().listRowSeparator(.hidden)
            }
        } else if there.isEmpty {
            words(
                Text("No computer of your network runs Tailscale yet. Install it there and sign in with the same account."),
                ink: Ink.secondary)
        } else if rows.isEmpty {
            words(Text("No matching computers"), ink: Ink.secondary)
        }
        // Who has no computer yet comes to the page of it, and out of that
        // network, from nowhere else.
        row(
            "Tailscale", StandLine(dot: own.stand.dot, words: own.words, ink: own.stand.ink), symbol: "network"
        ) {
            adding.path = [.tailscale]
        }
    }

    /// As a computer that is connected here lists them.
    @ViewBuilder private var listed: some View {
        let sources = Tailnet.sources(in: fleet)
        let origin = sources.first { $0.id == tailnet.origin }
        Menu {
            ForEach(sources) { host in
                Button {
                    tailnet.read(from: host, in: fleet)
                } label: {
                    Text(verbatim: fleet.computerName(host))
                }
            }
        } label: {
            // As the form's own menus have it.
            HStack(spacing: 0) {
                LabeledContent("Read From") {
                    HStack(spacing: 5) {
                        if let origin {
                            Text(verbatim: origin.profile.name)
                        } else if let first = sources.first {
                            Text(verbatim: first.profile.name)
                        } else {
                            Text("Choose")
                        }
                        Image(systemName: "chevron.up.chevron.down").font(.footnote.weight(.medium))
                            .accessibilityHidden(true)
                    }
                    .foregroundStyle(Color.primary)
                }
            }
            .frame(minHeight: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain).nearbyRow().accessibilityIdentifier("tailnet-source")
        if let list = tailnet.list {
            Toggle("Only Those That Answer", isOn: $verifiedOnly).toggleStyle(GreenSwitch())
                // A word a line at the largest text, and no word on two.
                .lineLimit(2).minimumScaleFactor(0.6)
                .frame(minHeight: Measure.target).nearbyRow().accessibilityIdentifier("verified-servers")
            found(list)
        }
        if let failure = tailnet.failure {
            words(Text(verbatim: failure), ink: Ink.waitingText).accessibilityIdentifier("tailnet-error")
        }
        if tailnet.loading {
            quiet("Reading")
        } else if let source = origin ?? sources.first, tailnet.origin != nil || tailnet.failure != nil {
            again("Read Again", id: "tailnet-refresh") { tailnet.read(from: source, in: fleet) }
        }
    }

    @ViewBuilder private func found(_ list: [TailComputer]) -> some View {
        let search = CommandSearch(query)
        let rows = list.filter { search.matches($0) && (!verifiedOnly || tailnet.verified($0, in: fleet)) }
        ForEach(rows) { item in
            let verified = tailnet.verified(item, in: fleet)
            let under = [item.address, said(item, verified: verified)].filter { !$0.isEmpty }
            row(
                item.name, Text(verbatim: under.joined(separator: type.isAccessibilitySize ? "\n" : " · ")),
                symbol: verified ? "checkmark.circle" : item.publishedSSH ? "terminal" : "circle"
            ) {
                adding.choose(
                    .init(
                        name: item.name, address: item.address, shell: !verified && item.publishedSSH,
                        system: item.system))
            }
        }
        if rows.isEmpty { words(Text("No matching computers"), ink: Ink.secondary) }
    }

    /// What is known of one: that it answers for itself, that one can sign in
    /// there, or only that it is there.
    private func said(_ item: TailComputer, verified: Bool) -> String {
        if verified { return String(localized: "It answers") }
        if item.publishedSSH { return String(localized: "You can sign in there") }
        return String(localized: "Online")
    }

    // MARK: Rows

    private func row(
        _ name: String, _ under: some View, symbol: String, busy: Bool = false, act: @escaping () -> Void
    ) -> some View {
        Button(action: act) {
            HStack(spacing: 14) {
                if !type.isAccessibilitySize {
                    Image(systemName: symbol).foregroundStyle(Ink.secondary).frame(width: 26).accessibilityHidden(true)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: name).lineLimit(2)
                    under.font(.subheadline).foregroundStyle(Ink.secondary)
                }
                Spacer(minLength: 4)
                if busy { ProgressView().controlSize(.small) } else { WaySign() }
            }
            .frame(minHeight: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain).nearbyRow().accessibilityIdentifier("nearby-" + name)
    }

    /// Something is going on: the last row, and never more than one.
    private func quiet(_ words: LocalizedStringKey) -> some View {
        HStack(spacing: 14) {
            ProgressView().controlSize(.small).frame(width: 26)
            Text(words).foregroundStyle(Ink.secondary)
        }
        .frame(minHeight: Measure.target).accessibilityElement(children: .combine)
        .nearbyRow().listRowSeparator(.hidden).accessibilityIdentifier("nearby-busy")
    }

    private func again(_ title: LocalizedStringKey, id: String, act: @escaping () -> Void) -> some View {
        Button(title, action: act).quietWay()
            .nearbyRow().listRowSeparator(.hidden).accessibilityIdentifier(id)
    }

    private func words(_ words: Text, ink: Color) -> some View {
        words.font(.subheadline).foregroundStyle(ink).fixedSize(horizontal: false, vertical: true)
            .nearbyRow().listRowSeparator(.hidden)
    }
}

extension View {
    /// A row of this list, which stands on the sheet's own ground.
    fileprivate func nearbyRow() -> some View {
        listRowInsets(.init(top: 6, leading: Measure.margin, bottom: 6, trailing: Measure.margin))
            .listRowBackground(Color.clear)
    }
}
