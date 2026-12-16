import MoonshipLink
import SwiftUI

extension SharedSurface.Kind {
    var icon: String {
        switch self {
        case .display: "display"
        case .window: "macwindow"
        case .browser: "globe"
        case .simulator: "iphone"
        }
    }
    var heading: LocalizedStringKey {
        switch self {
        case .display: "Screens"
        case .window: "Windows"
        case .browser: "Browser pages"
        case .simulator: "Simulators"
        }
    }
}

struct LiveScreens: View {
    private struct Selection: Identifiable {
        let surface: SharedSurface
        let route: DirectDestination
        let connection: UUID
        var id: String { surface.id }
    }
    @Environment(Fleet.self) private var fleet
    let host: Computer
    let preferred: SharedSurface.Kind?
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase
    @Environment(\.dynamicTypeSize) private var type
    @State private var revision = UUID()
    @State private var catalog: ScreenCatalog?
    @State private var failed = false
    @State private var loading = false
    @State private var selected: Selection?
    @State private var location: DirectDestination?
    @State private var search = ""
    private var order: [SharedSurface.Kind] {
        let groups: [SharedSurface.Kind] = [.display, .window, .browser, .simulator]
        if let preferred { return [preferred] + groups.filter { $0 != preferred } }
        return groups
    }
    private struct Reload: Equatable {
        let revision: UUID
        let connection: UUID
        let active: Bool
    }

    // Keep the selected surface and the player inside one full screen
    // presentation. Adapting a sheet underneath a second cover during a
    // fold can otherwise dismiss the player and discard its input state.
    var body: some View {
        Group {
            if let item = selected {
                LiveViewer(
                    dismiss: { selected = nil }, host: host, source: item.surface,
                    origin: item.connection, initial: item.route
                )
                .id(item.id)
            } else {
                NavigationStack { picker }
            }
        }
        .task(
            id: Reload(
                revision: revision, connection: host.connectionID, active: phase == .active && host.canRequestVideo)
        ) {
            guard phase == .active, host.canRequestVideo else {
                location = nil
                catalog = nil
                return
            }
            await refresh()
        }
    }

    private var picker: some View {
        Group {
            if !host.canRequestVideo {
                ContentUnavailableView {
                    Label("Screens come over Moonship Direct", systemImage: "display")
                } description: {
                    Text("Pair this phone with Moonship Direct on the Mac to see its screens, windows and simulators.")
                } actions: {
                    if host.profile.route == nil && host.profile.mode == .moonship {
                        NavigationLink("Moonship Direct") { DirectSettings(host: host) }
                            .buttonStyle(.borderedProminent)
                    }
                }
            } else if failed {
                ContentUnavailableView {
                    Label("No response from the Mac", systemImage: "display.trianglebadge.exclamationmark")
                } description: {
                    Text("Check Moonship Direct on the Mac and refresh the list.")
                } actions: {
                    Button("Try again") { revision = UUID() }

                }
            } else if let catalog {
                switch catalog.state {
                case .available: sources(catalog)
                case .off:
                    ContentUnavailableView {
                        Label("Window sharing is off", systemImage: "macwindow")
                    } description: {
                        Text(
                            "To share one window, turn on screen sharing in Moonship Direct on the Mac."
                        )
                    }
                case .permission:
                    ContentUnavailableView {
                        Label("Screen permission required", systemImage: "lock.shield")
                    } description: {
                        Text(
                            "On the Mac, allow Moonship Direct in Privacy & Security → Screen & System Audio Recording. No audio is captured."
                        )
                    } actions: {

                    }
                }
            } else {
                ProgressView("Looking for windows…")
            }
        }
        .sheetTitle("Screens")
        .toolbar {
            if host.canRequestVideo {
                ToolbarItem(placement: .primaryAction) {
                    Button("Refresh", systemImage: "arrow.clockwise") { revision = UUID() }.disabled(loading)
                }
            }
        }
    }

    private func sources(_ catalog: ScreenCatalog) -> some View {
        let term = search.trimmingCharacters(in: .whitespacesAndNewlines)
        let matches = catalog.sources.filter {
            term.isEmpty || $0.name.localizedCaseInsensitiveContains(term)
                || $0.title.localizedCaseInsensitiveContains(term)
        }
        return List {
            ForEach(order, id: \.self) { kind in
                let rows = matches.filter { $0.kind == kind }
                if !rows.isEmpty {
                    Section {
                        ForEach(rows) { row in
                            Button {
                                guard let location, host.canRequestVideo, host.pairedDestinations.contains(location)
                                else { return }
                                selected = Selection(surface: row, route: location, connection: host.connectionID)
                            } label: {
                                HStack(spacing: 12) {
                                    if !type.isAccessibilitySize {
                                        Image(systemName: kind.icon).font(.title3).foregroundStyle(Ink.secondary)
                                            .frame(width: 32)
                                    }
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(verbatim: row.name).font(.headline)
                                        if !row.title.isEmpty && row.title != row.name {
                                            Text(verbatim: row.title).font(.subheadline).lineLimit(
                                                type.isAccessibilitySize ? nil : 2)
                                        }
                                        Text(verbatim: "\(row.width) × \(row.height)")
                                            .font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                                    }
                                    Spacer(minLength: 0)
                                }.frame(minHeight: 58).contentShape(.rect)
                            }.buttonStyle(.plain).accessibilityIdentifier("live-source-" + row.id)
                        }
                    } header: {
                        Text(kind.heading)
                    } footer: {
                        if kind == order.last {
                            Text(catalog.allowsInput ? "View or control · QUIC" : "View only · QUIC")
                        }
                    }
                }
            }
            if catalog.sources.isEmpty { Text("No visible windows").foregroundStyle(.secondary) }
            if !term.isEmpty && !catalog.sources.isEmpty && matches.isEmpty {
                EmptySearch("No matching screens", text: $search, id: "live")
                    .listRowInsets(.init()).listRowBackground(Color.clear)
            }
        }
        .listFilter("Find a screen or window", text: $search, id: "live")
        .scrollDismissesKeyboard(.immediately)
        .refreshable { await refresh() }
    }

    private func refresh() async {
        let token = revision
        let connection = host.connectionID
        loading = true
        failed = false
        defer { if token == revision { loading = false } }
        do {
            let (result, route) = try await host.readPairedService { destination in
                let stream = try await destination.open(.displays)
                defer { stream.close() }
                return try await stream.limited(to: .seconds(6)) {
                    try await stream.message(ScreenCatalog.self)
                }
            }
            guard result.valid else { throw LinkFailure.invalid }
            guard !Task.isCancelled, token == revision, connection == host.connectionID, phase == .active else {
                return
            }
            location = route
            catalog = result
            #if DEBUG && targetEnvironment(simulator)
                if route.host == "127.0.0.1", selected == nil, let id = LiveFixture.source,
                    let item = result.sources.first(where: { $0.id == id })
                {
                    let delay = Int(ProcessInfo.processInfo.environment["MS_WINDOW_DELAY"] ?? "") ?? 0
                    if delay > 0 { try await Task.sleep(for: .milliseconds(min(delay, 3000))) }
                    try Task.checkCancellation()
                    selected = Selection(surface: item, route: route, connection: connection)
                }
            #endif
        } catch {
            guard !Task.isCancelled, token == revision, connection == host.connectionID else { return }
            failed = true
        }
    }
}
