import MoonshipBridge
import MoonshipLink
import SwiftUI

struct DiscoverComputers: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    @State private var nearby = Nearby()
    @State private var tailscale = false
    @State private var source: UUID?
    @State private var loading = false
    @State private var importing = false
    @State private var failure: String?
    @State private var list: [TailComputer]?
    private struct Confirmation: Sendable {
        let peer: String
        let route: DirectDestination
        let latency: Double
    }
    @State private var checked = [UUID: Confirmation]()
    @State private var query = ""
    @State private var verifiedOnly = false
    @State private var request: Task<Void, Never>?
    @State private var origin: UUID?
    var forScreen = false
    let choose: (ComputerHint) -> Void

    private var candidates: [Computer] {
        let available = fleet.computers.filter(\.canInspectServices)
        return available.filter(\.canInteract) + available.filter { !$0.canInteract }
    }
    private var provider: Computer? { candidates.first { $0.id == source } ?? candidates.first }

    private var canFilter: Bool {
        tailscale ? list?.isEmpty == false : nearby.busy && (!nearby.offers.isEmpty || !query.isEmpty)
    }

    var body: some View {
        List {
            Section {
                Picker("Network", selection: $tailscale) {
                    Text("Local network").tag(false)
                    Text(verbatim: "Tailscale").tag(true)
                }.pickerStyle(.segmented).accessibilityIdentifier("discovery-network")
            }.listRowInsets(.init()).listRowBackground(Color.clear)
            if tailscale { tailSection } else { lanSection }
            Section {
                Button("Enter an address", systemImage: "keyboard") { dismiss() }.labelStyle(FormActionLabel())
            } footer: {
                Text("Choosing a computer fills in its address. You’ll verify its identity before signing in.")
            }
        }
        .listFilter("Filter computers", text: $query, id: "discovery", enabled: canFilter)
        .scrollDismissesKeyboard(.immediately)
        .navigationTitle("Find computers")
        .navigationBarTitleDisplayMode(.inline)
        .onChange(of: tailscale) { reset() }
        .onChange(of: phase) { if phase == .background { reset() } }
        .onDisappear { reset() }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.json]) { selection in
            if case .success(let url) = selection { load(from: nil, url: url) }
        }
    }

    @ViewBuilder private var lanSection: some View {
        Section {
            if nearby.busy {
                Button("Stop looking", systemImage: "stop.circle") { nearby.stop() }
            } else {
                Button {
                    nearby.start(forScreen: forScreen)
                } label: {
                    Label("Search this network", systemImage: "dot.radiowaves.left.and.right").labelStyle(
                        FormActionLabel())
                }
                .accessibilityIdentifier("lan-discover")
            }
            if let error = nearby.error {
                Text(verbatim: error).font(.footnote).foregroundStyle(StatusInk.waiting.color)
            }
        } footer: {
            if forScreen {
                Text("Find nearby computers that announce Screen Sharing or VNC over Bonjour.")
            } else {
                Text("Find nearby Macs and SSH servers that announce themselves over Bonjour. No VPN is required.")
            }
        }
        if nearby.busy {
            let search = CommandSearch(query)
            let offers = nearby.offers.filter { search.score($0.name, service($0)) != nil }
            Section {
                if offers.isEmpty && !search.isEmpty {
                    EmptySearch("No matching computers", text: $query, id: "discovery")
                } else if nearby.offers.isEmpty {
                    HStack(spacing: 12) {
                        ProgressView()
                        Text("Listening for computers…").foregroundStyle(.secondary)
                    }
                }
                ForEach(offers) { offer in
                    Button {
                        nearby.resolve(offer) { select($0) }
                    } label: {
                        HStack {
                            if !type.isAccessibilitySize {
                                Image(
                                    systemName: forScreen
                                        ? "display" : offer.direct ? "bolt.horizontal.circle" : "terminal"
                                )
                                .font(.title2).foregroundStyle(StatusInk.working.color)
                            }
                            VStack(alignment: .leading, spacing: 4) {
                                Text(verbatim: offer.name).font(.headline)
                                Text(verbatim: service(offer)).foregroundStyle(.secondary)
                            }
                            Spacer()
                            if offer.id == nearby.resolving {
                                ProgressView()
                            } else {
                                Image(systemName: "chevron.right").font(.footnote).foregroundStyle(.secondary)
                            }
                        }.frame(minHeight: 48).contentShape(.rect)
                    }.buttonStyle(.plain).disabled(nearby.resolving != nil)
                }
            } header: {
                Text("Nearby")
            }
        }
    }

    private func service(_ offer: Nearby.Offer) -> String {
        forScreen ? "OpenScreens · VNC" : offer.direct ? "Moonship Direct" : "SSH"
    }

    @ViewBuilder private var tailSection: some View {
        if list == nil { tailProvider }
        if let list {
            let search = CommandSearch(query)
            let rows = list.filter { item in
                search.matches(item) && (!verifiedOnly || verified(item) != nil)
            }
            // Never include a hidden computer when the user requests
            // development servers from the filtered directory.
            let connected = candidates.filter { host in
                rows.contains { confirmation($0, on: host) != nil }
            }
            Section {
                HStack(spacing: 12) {
                    let current = candidates.first { $0.id == origin }
                    Button {
                        reset()
                    } label: {
                        HStack(spacing: 8) {
                            Image(systemName: origin == nil ? "doc" : "desktopcomputer")
                            if let current {
                                Text(verbatim: current.profile.name).lineLimit(1)
                            } else if origin == nil {
                                Text("Imported status")
                            } else {
                                Text("Change source")
                            }
                            Image(systemName: "chevron.down").font(.caption.weight(.semibold))
                        }
                        .frame(minHeight: 44).contentShape(.rect)
                    }.accessibilityHint("Change source").accessibilityIdentifier("tailnet-source")
                    Spacer(minLength: 0)
                    if let current {
                        Button {
                            load(from: current, url: nil)
                        } label: {
                            Label("Refresh", systemImage: "arrow.clockwise")
                                .labelStyle(.iconOnly).frame(width: 44, height: 44)
                                .contentShape(.rect)
                        }.accessibilityIdentifier("tailnet-refresh")
                    }
                }.buttonStyle(.borderless).listRowInsets(.init(top: 0, leading: 18, bottom: 0, trailing: 8))
                if !forScreen && !connected.isEmpty {
                    Button("Find development servers", systemImage: "server.rack") {
                        fleet.panel = .servers(connected.map(\.id))
                    }.accessibilityIdentifier("tailnet-servers")
                }
            }.listSectionSpacing(12)
            Section {
                if !list.isEmpty && origin != nil && !forScreen {
                    Toggle("Verified servers only", isOn: $verifiedOnly)
                        .accessibilityIdentifier("verified-servers")
                }
                if rows.isEmpty {
                    if !search.isEmpty {
                        EmptySearch("No matching computers", text: $query, id: "discovery")
                    } else if verifiedOnly {
                        Text("No verified servers").foregroundStyle(.secondary)
                    } else {
                        Text("No matching computers").foregroundStyle(.secondary)
                    }
                }
                ForEach(rows) { item in row(item) }
            } header: {
                if origin != nil { Text("Online computers") } else { Text("Online when exported") }
            } footer: {
                if origin == nil {
                    Text("Imported results reflect the time of export. No services have been checked.")
                } else if forScreen {
                    Text("Online means connected to Tailscale. Verify screen sharing when you open the desktop.")
                } else {
                    Text(
                        "Online means connected to Tailscale. A verified server has an authenticated session or answered a signed-in Direct check. An SSH key alone doesn’t confirm availability."
                    )
                }
            }.listSectionSpacing(12)
        }
    }

    private var tailProvider: some View {
        Section {
            if let selected = provider {
                if candidates.count > 1 {
                    Picker(
                        "Read from",
                        selection: Binding(
                            get: { source ?? selected.id },
                            set: {
                                source = $0
                                reset()
                            })
                    ) {
                        ForEach(candidates) { host in Text(verbatim: host.profile.name).tag(host.id) }
                    }
                } else {
                    LabeledContent("Read from", value: selected.profile.name)
                }
                Button {
                    load(from: selected, url: nil)
                } label: {
                    Label("Find online computers", systemImage: "arrow.clockwise")
                }.disabled(loading).accessibilityIdentifier("tailnet-refresh")
            }
            Button("Import status file", systemImage: "square.and.arrow.down") { importing = true }
                .disabled(loading)
            if loading {
                HStack {
                    ProgressView()
                    Text("Checking paired servers…").font(.footnote)
                }
            }
            if let failure {
                Text(verbatim: failure).font(.callout).foregroundStyle(StatusInk.waiting.color)
            }
        } footer: {
            if provider == nil {
                Text(
                    "Connect to a computer running Tailscale, or import a JSON file from tailscale status --json. You don’t need an API key."
                )
            } else {
                Text(
                    "Read the selected computer’s Tailscale list or import a status file. Imported results reflect the time of export."
                )
            }
        }
    }

    private func confirmation(_ item: TailComputer, on host: Computer) -> String? {
        guard !forScreen, let origin, host.canInspectServices else { return nil }
        if item.source && origin == host.id { return host.serviceName }
        if host.canInteract && item.matches(host.address) { return host.transportName }
        if let response = checked[host.id], response.peer == item.id,
            host.pairedDestinations.contains(response.route)
        {
            return "Direct · " + TimingSamples.time(response.latency)
        }
        return nil
    }

    private func verified(_ item: TailComputer) -> String? {
        guard !forScreen, origin != nil else { return nil }
        for host in candidates {
            if let value = confirmation(item, on: host) { return value }
        }
        return nil
    }

    private func row(_ item: TailComputer) -> some View {
        let confirmed = verified(item)
        return Button {
            select(
                .init(
                    name: item.name, address: item.address, shell: !forScreen && confirmed == nil && item.publishedSSH,
                    system: item.system))
        } label: {
            HStack(alignment: .top, spacing: 12) {
                if !type.isAccessibilitySize {
                    Image(systemName: confirmed == nil ? "desktopcomputer" : "checkmark.shield.fill")
                        .font(.title3).frame(width: 32, height: 32)
                        .foregroundStyle(confirmed == nil ? StatusInk.working.color : StatusInk.finished.color)
                        .accessibilityHidden(true)
                }
                VStack(alignment: .leading, spacing: 5) {
                    Text(verbatim: item.name).font(.headline).lineLimit(3)
                    Text(verbatim: [item.address, item.system].filter { !$0.isEmpty }.joined(separator: " · "))
                        .font(.system(.footnote, design: .monospaced)).foregroundStyle(.secondary)
                    if let confirmed {
                        Text("Verified · \(confirmed)").font(.caption.weight(.semibold))
                            .foregroundStyle(StatusInk.finished.color)
                    } else if !forScreen && item.publishedSSH {
                        Text("SSH key advertised").font(.caption).foregroundStyle(.secondary)
                    } else {
                        Text("Online · service unverified").font(.caption).foregroundStyle(.secondary)
                    }
                }
                Spacer(minLength: 2)
                Image(systemName: "chevron.right").font(.footnote).foregroundStyle(.secondary).padding(.top, 6)
            }.padding(.vertical, 3).contentShape(.rect)
        }.buttonStyle(.plain)
    }

    private func select(_ hint: ComputerHint) {
        choose(hint)
        dismiss()
    }

    private func reset() {
        nearby.stop()
        request?.cancel()
        request = nil
        loading = false
        checked = [:]
        list = nil
        failure = nil
        origin = nil
        query = ""
        verifiedOnly = false
    }

    private func load(from source: Computer?, url: URL?) {
        reset()
        loading = true
        request = Task {
            defer { if !Task.isCancelled { loading = false } }
            do {
                let peers: [TailComputer]
                if let source {
                    peers = try await ComputerDirectory.online(through: source)
                } else if let url {
                    peers = try await ComputerDirectory.load(url)
                } else {
                    return
                }
                try Task.checkCancellation()
                origin = source?.id
                list = peers
                // Never make network requests based on untrusted files.
                // Only check saved addresses for which we already hold a
                // pinned mutual TLS pairing.
                guard let source, !forScreen else { return }
                var targets = [(UUID, String, DirectDestination)]()
                for host in candidates where host.id != source.id {
                    for route in host.pairedDestinations {
                        guard let match = peers.first(where: { !$0.source && $0.matches(route.host) }) else { continue }
                        if confirmation(match, on: host) == nil {
                            targets.append((host.id, match.id, route))
                        }
                        break
                    }
                }
                await withTaskGroup(of: (UUID, Confirmation?).self) { group in
                    var active = 0
                    for (id, peer, target) in targets {
                        if Task.isCancelled { break }
                        if active == 3, let (key, result) = await group.next() {
                            guard !Task.isCancelled else { break }
                            checked[key] = result
                            active -= 1
                        }
                        group.addTask {
                            guard !Task.isCancelled, let latency = try? await target.ping() else { return (id, nil) }
                            return (id, Confirmation(peer: peer, route: target, latency: latency))
                        }
                        active += 1
                    }
                    for await (key, result) in group where !Task.isCancelled { checked[key] = result }
                }
            } catch {
                guard !Task.isCancelled else { return }
                failure = String(
                    localized:
                        "Couldn’t read Tailscale status. Check that Tailscale is running on the selected computer or choose a current JSON export."
                )
            }
        }
    }
}
