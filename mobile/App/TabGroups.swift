import MoonshipBridge
import SwiftUI

struct SavedPage: Codable, Equatable {
    let url: URL
    let zoom: CGFloat
    let viewport: CGFloat
    let desktop: Bool

    init(url: URL, zoom: CGFloat = 1, viewport: CGFloat = 0, desktop: Bool = false, includeParameters: Bool) throws {
        guard var parts = URLComponents(url: url, resolvingAgainstBaseURL: false) else { throw BridgeFailure.malformed }
        if !includeParameters {
            parts.query = nil
            parts.fragment = nil
        }
        guard let address = parts.url else { throw BridgeFailure.malformed }
        self.url = address
        self.zoom = zoom
        self.viewport = viewport
        self.desktop = desktop
        _ = try checkedSite()
    }

    func checkedSite() throws -> Site {
        guard (0.5...3).contains(zoom), viewport == 0 || (240...2048).contains(viewport) else {
            throw BridgeFailure.malformed
        }
        return try Site(url.absoluteString)
    }
}

/// Persist only explicitly saved tab settings. Web storage, cookies,
/// on-device listener ports, forms and navigation history never enter it.
struct SavedTabs: Identifiable, Codable, Equatable {
    var id = UUID()
    let name: String
    let pages: [SavedPage]
    let selection: Int
    let dock: Browser.Dock
    let share: Double

    func sites() throws -> [Site] {
        guard !pages.isEmpty, pages.count <= Browser.pageLimit, pages.indices.contains(selection),
            (0.1...0.9).contains(share)
        else { throw BridgeFailure.malformed }
        return try pages.map { try $0.checkedSite() }
    }
    var portList: String {
        let sites = (try? sites()) ?? []
        return Set(sites.filter(\.loopback).map(\.port)).sorted().map(String.init).joined(separator: ", ")
    }
}

extension Browser {
    static var full: BridgeFailure {
        .remote(String(localized: "Close a browser tab to make room."))
    }

    func group(_ name: String, includeParameters: Bool) throws -> SavedTabs {
        let clean = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty, clean.count <= 64, let index = pages.firstIndex(where: { $0.id == selected }) else {
            throw BridgeFailure.malformed
        }
        let entries = try pages.map {
            try SavedPage(
                url: $0.displayURL ?? $0.site.url, zoom: $0.zoom, viewport: $0.viewport,
                desktop: $0.desktop, includeParameters: includeParameters)
        }
        return SavedTabs(name: clean, pages: entries, selection: index, dock: dock, share: share)
    }

    /// A single confirmation lists every port. Acquire all tunnels before
    /// any tab is loaded, then commit them together or close every listener.
    func restore(_ group: SavedTabs, on session: SSHSession?) {
        guard !loading else { return }
        failure = nil
        loading = true
        loadingGroup = true
        job = Task { [self] in
            var tunnels = [Int: PortForward]()
            var prepared = [Page]()
            defer {
                for tunnel in tunnels.values { tunnel.close() }
                for page in prepared { page.stop() }
                loadingGroup = false
                loading = false
                job = nil
            }
            do {
                let sites = try group.sites()
                guard pages.count + sites.count <= Self.pageLimit else { throw Self.full }
                for (index, site) in sites.enumerated() where site.loopback {
                    try Task.checkCancellation()
                    guard let session, session.active else { throw BridgeFailure.disconnected }
                    tunnels[index] = try await PortForward.start(on: session, port: site.port, lifetime: .recoverable)
                }
                try Task.checkCancellation()
                guard tunnels.values.allSatisfy(\.active) else { throw BridgeFailure.disconnected }
                for (index, site) in sites.enumerated() {
                    let page = try Page(site: site, forward: tunnels[index], settings: group.pages[index])
                    page.newTab = { [weak self] url in self?.open(url) }
                    prepared.append(page)
                }
                pages.append(contentsOf: prepared)
                selected = prepared[group.selection].id
                dock = group.dock
                share = group.share
                tunnels.removeAll()
                prepared.removeAll()
            } catch {
                if !Task.isCancelled { failure = error.localizedDescription }
            }
        }
    }
}

struct TabGroups: View {
    let host: Computer
    let browser: Browser
    @State private var name = ""
    @FocusState private var editing: Bool
    @State private var includeParameters = false
    @State private var request: SavedTabs?
    @State private var failure: String?
    @Environment(\.dismiss) private var dismiss

    private var hasParameters: Bool {
        browser.pages.contains {
            guard let url = $0.displayURL else { return false }
            return url.query() != nil || url.fragment() != nil
        }
    }

    var body: some View {
        Form {
            if !browser.pages.isEmpty {
                Section {
                    TextField("Group name", text: $name).focused($editing).accessibilityIdentifier("tab-group-name")
                    if hasParameters { Toggle("Include query strings and fragments", isOn: $includeParameters) }
                    Button("Save open tabs", systemImage: "square.and.arrow.down", action: save)
                        .disabled(
                            name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || name.count > 64
                                || browser.loading
                        )
                        .accessibilityIdentifier("save-tab-group")
                } footer: {
                    if hasParameters {
                        Text(
                            "Links may contain access tokens. Query strings and fragments are skipped unless you include them."
                        )
                    } else {
                        Text("Save addresses and preview settings to this device’s Keychain.")
                    }
                }
            }
            if let groups = host.profile.savedTabs, !groups.isEmpty {
                Section(host.profile.name) {
                    ForEach(groups) { group in
                        Button {
                            request = group
                        } label: {
                            HStack {
                                Image(systemName: "rectangle.stack")
                                VStack(alignment: .leading, spacing: 4) {
                                    Text(verbatim: group.name).foregroundStyle(.primary)
                                    Text(verbatim: group.pages.compactMap(\.url.host).joined(separator: " · "))
                                        .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                }
                                Spacer()
                                Text(verbatim: String(group.pages.count)).font(.caption.monospacedDigit())
                                    .padding(.horizontal, 9).padding(.vertical, 5).background(.quinary, in: .capsule)
                            }
                        }.accessibilityIdentifier("open-tab-group")
                            .swipeActions {
                                Button("Delete", systemImage: "trash", role: .destructive) {
                                    host.profile.savedTabs?.removeAll { $0.id == group.id }
                                    host.changed?()
                                }
                            }
                    }
                }
            }
        }
        .sheetTitle("Tab groups")
        .confirmationDialog(
            "Open these tabs?",
            isPresented: Binding(
                get: { request != nil },
                set: { if !$0 { request = nil } }), titleVisibility: .visible, presenting: request
        ) { group in
            Button("Open group") {
                browser.restore(group, on: host.canInteract ? host.ssh : nil)
                dismiss()
            }.disabled(!group.portList.isEmpty && !host.canInteract)
            Button("Cancel", role: .cancel) {}
        } message: { group in
            if group.portList.isEmpty {
                Text(verbatim: group.name)
            } else {
                Text(
                    "Open private tunnels to \(host.profile.name) for ports \(group.portList) while these tabs are open."
                )
            }
        }
        .alert("Tab groups", isPresented: Binding(get: { failure != nil }, set: { if !$0 { failure = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: failure ?? "")
        }
    }

    private func save() {
        do {
            let group = try browser.group(name, includeParameters: includeParameters)
            let updated = [group] + (host.profile.savedTabs ?? [])
            guard try JSONEncoder().encode(updated).count < 128 * 1024 else {
                throw BridgeFailure.remote(String(localized: "Delete a saved group to make room."))
            }
            host.profile.savedTabs = updated
            host.changed?()
            editing = false
            name = ""
            includeParameters = false
        } catch { failure = error.localizedDescription }
    }
}
