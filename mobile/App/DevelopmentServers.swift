import MoonshipBridge
import MoonshipLink
import SwiftUI

extension DirectDestination {
    func servers() async throws -> [DevelopmentServer] {
        let stream = try await open(.servers)
        defer { stream.close() }
        let rows = try await stream.limited(to: .seconds(6)) {
            try await stream.message([DevelopmentServer].self, maximum: 65536)
        }
        guard rows.count <= 128, Set(rows.map(\.id)).count == rows.count, rows.allSatisfy(\.valid)
        else { throw LinkFailure.invalid }
        return rows
    }
}

enum AppInventory {
    // Only the signed-in account's local LISTEN sockets. Do not collect
    // process arguments or initiate network requests to detect protocols.
    static let command = #"""
        for tool in /usr/sbin/lsof /usr/bin/lsof /sbin/lsof; do
          if test -x "$tool"; then
            "$tool" -nP -a -u "$(id -u)" -iTCP -sTCP:LISTEN -Fpcnt
            status=$?
            test "$status" = 1 && exit 0
            exit "$status"
          fi
        done
        exit 127
        """#

    struct Report: Sendable {
        let connection: UUID
        let rows: [DevelopmentServer]
        let route: DirectDestination?
    }

    @MainActor static func servers(_ host: Computer) async throws -> Report {
        guard host.canInspectServices else { throw BridgeFailure.disconnected }
        var route: DirectDestination?
        let connection = host.connectionID
        let apps: [DevelopmentServer]
        if let ssh = host.ssh, ssh.active {
            var query = command
            #if DEBUG && targetEnvironment(simulator)
                if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") {
                    query =
                        #"test "$MOONSHIP_RUNTIME_DIR" = "$HOME/run" && printf 'p1\ncPython\ntIPv4\nn127.0.0.1:%s\n' "$(cat "$HOME/preview-port")""#
                }
            #endif
            let report = try await ssh.run(query, limit: 256 << 10, seconds: 6)
            apps = try DevelopmentServer.localListeners(in: report)
        } else {
            let result = try await host.readPairedService { try await $0.servers() }
            apps = result.0
            route = result.1
        }
        try Task.checkCancellation()
        guard host.canInspectServices, host.connectionID == connection else { throw BridgeFailure.disconnected }
        return Report(connection: connection, rows: apps, route: route)
    }
}

struct DevelopmentServers: View {
    let hosts: [Computer]
    var inInspector = false
    let select: (Computer, String) -> Void
    @Environment(\.scenePhase) private var phase
    @State private var revision = UUID()
    @State private var secure = false
    @State private var query = ""
    @State private var results = [UUID: AppInventory.Report]()
    @State private var pending: ServicePreview?
    @State private var open: ServicePreview?
    @State private var failures = Set<UUID>()
    private struct Request: Equatable {
        let id: UUID
        let active: Bool
        let connections: [UUID]
    }

    private struct ServerGroup: Identifiable {
        let host: Computer
        let report: AppInventory.Report?
        let rows: [DevelopmentServer]
        var id: UUID { host.id }
        @MainActor var isLoading: Bool { report == nil && host.canInspectServices }
    }

    /// Work only with the inventory already received. Typing never changes
    /// the request identity and never starts a tunnel.
    private func matches(_ search: CommandSearch) -> [ServerGroup] {
        hosts.compactMap { host in
            let report = results[host.id].flatMap { report in
                host.canInspectServices && host.connectionID == report.connection ? report : nil
            }
            let name = hosts.count > 1 ? host.profile.name + " " + host.profile.accountLabel : host.profile.name
            let rows = report?.rows.filter { search.matches($0, on: name) } ?? []
            if !search.isEmpty && rows.isEmpty && report != nil { return nil }
            return ServerGroup(host: host, report: report, rows: rows)
        }
    }

    var body: some View {
        let search = CommandSearch(query)
        let groups = matches(search)
        let loading = groups.contains { $0.isLoading && !failures.contains($0.id) }
        return List {
            if inInspector {
                HStack(spacing: 0) {
                    Text("Servers").font(.subheadline.weight(.medium))
                    Spacer(minLength: 0)
                    DeskButton(title: "Refresh", symbol: "arrow.clockwise", id: "inspector-refresh") {
                        revision = UUID()
                    }
                }
                .listRowInsets(.init(top: 0, leading: 12, bottom: 0, trailing: 0))
                .listRowSeparator(.hidden).listRowBackground(Color.clear)
            }
            Section {
                Toggle("Use HTTPS", isOn: $secure)
                    .listRowBackground(inInspector ? Color.clear : nil)
            } footer: {
                if !inInspector && search.isEmpty {
                    Text(
                        "Only development tools listening under your account are listed. Choose a port to open a private preview."
                    )
                }
            }
            if hosts.isEmpty {
                Text("Connect to a computer first.").foregroundStyle(.secondary)
            } else if !search.isEmpty && !loading && groups.allSatisfy({ $0.rows.isEmpty }) {
                EmptySearch("No matching servers", text: $query, id: "servers")
            }
            ForEach(groups) { group in
                let host = group.host
                Section {
                    if !host.canInspectServices {
                        Text(host.statusLabel).foregroundStyle(.secondary)
                    } else if failures.contains(host.id) {
                        Text(
                            "Couldn’t read listeners. Enable development previews on the Mac or connect with SSH to a computer with lsof."
                        )
                        .font(.callout).foregroundStyle(.secondary)
                    } else if let report = group.report {
                        if group.rows.isEmpty {
                            Text("No development servers found").foregroundStyle(.secondary)
                        }
                        ForEach(group.rows) { app in
                            Button {
                                guard host.canInspectServices, host.connectionID == report.connection else { return }
                                let url = (secure ? "https" : "http") + "://" + app.endpoint
                                if host.canInteract {
                                    select(host, url)
                                } else if let route = report.route, host.pairedDestinations.contains(route) {
                                    pending = ServicePreview(
                                        host: host, connection: report.connection, route: route, server: app,
                                        address: url)
                                }
                            } label: {
                                HStack(spacing: 12) {
                                    if !inInspector {
                                        Image(systemName: "globe").font(.title2).foregroundStyle(
                                            StatusInk.working.color)
                                    }
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(verbatim: app.runtime).font(.headline)
                                        Text(verbatim: app.endpoint).font(
                                            .system(.subheadline, design: .monospaced)
                                        )
                                        .foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                    Image(systemName: "arrow.up.right").foregroundStyle(.secondary)
                                }.frame(minHeight: 52).contentShape(.rect)
                            }.buttonStyle(.plain).accessibilityIdentifier("running-server")
                                .listRowBackground(inInspector ? Color.clear : nil)
                        }
                    } else {
                        ProgressView()
                    }
                } header: {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(verbatim: host.profile.name + "  ·  " + host.serviceName)
                        if hosts.count > 1 {
                            Text(verbatim: host.profile.accountLabel).font(.caption.monospaced())
                                .textCase(nil).lineLimit(2).truncationMode(.middle)
                        }
                    }
                }
            }
        }
        .listFilter("Computer, app or port", text: $query, id: "servers", enabled: !inInspector && !hosts.isEmpty)
        .scrollDismissesKeyboard(.immediately)
        .sheetTitle("Development servers")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("Refresh", systemImage: "arrow.clockwise") { revision = UUID() }
            }
        }
        .alert(
            "Open private preview?", isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
            presenting: pending
        ) { request in
            Button("Open tunnel") { if request.valid { open = request } }
            Button("Cancel", role: .cancel) {}
        } message: { request in
            Text(
                "Open \(request.server.endpoint) on \(request.host.profile.name) without starting a terminal. The tunnel closes when you leave the preview."
            )
        }
        .sheet(item: $open) { request in
            NavigationStack { PrivatePreview(request: request) }
        }
        .onChange(of: phase) {
            if phase == .background {
                pending = nil
                open = nil
            }
        }
        .task(
            id: Request(
                id: revision, active: phase == .active,
                connections: hosts.compactMap { $0.canInspectServices ? $0.connectionID : nil })
        ) {
            results = [:]
            failures = []
            guard phase == .active else { return }
            await withTaskGroup(of: (UUID, AppInventory.Report?).self) { group in
                var pending = 0
                for host in hosts where host.canInspectServices {
                    if Task.isCancelled { break }
                    if pending >= 4, let row = await group.next() {
                        update(row)
                        pending -= 1
                    }
                    group.addTask { (host.id, try? await AppInventory.servers(host)) }
                    pending += 1
                }
                for await row in group { update(row) }
            }
        }
    }
    private func update(_ row: (UUID, AppInventory.Report?)) {
        guard !Task.isCancelled else { return }
        if let servers = row.1 { results[row.0] = servers } else { failures.insert(row.0) }
    }
}
