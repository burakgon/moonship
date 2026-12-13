import MoonshipBridge
import MoonshipLink
import SwiftUI
import WebKit

/// A preview from a paired, stopped computer must never use the
/// workspace's tab history, launch its shell or reconnect after closing.
struct ServicePreview: Identifiable {
    let id = UUID()
    let host: Computer
    let connection: UUID
    let route: DirectDestination
    let server: DevelopmentServer
    let address: String

    @MainActor var valid: Bool {
        host.connectionID == connection && host.state == .idle && host.canInspectServices
            && host.pairedDestinations.contains(route)
    }

    @MainActor func start() async throws -> Page {
        guard valid else { throw BridgeFailure.disconnected }
        let site = try Site(address)
        guard site.loopback, site.port == server.port, site.ipv6 == server.ipv6, server.valid else {
            throw BridgeFailure.malformed
        }
        let forward = try await PortForward.start(
            preview: .init(address: route.host, ticket: route.ticket, server: server))
        do {
            try Task.checkCancellation()
            guard valid, forward.active else { throw BridgeFailure.disconnected }
            return try Page(site: site, forward: forward)
        } catch {
            forward.close()
            throw error
        }
    }
}

struct PrivatePreview: View {
    let request: ServicePreview
    @Environment(\.scenePhase) private var phase
    @Environment(\.dismiss) private var dismiss
    @State private var page: Page?
    @State private var failed = false
    @State private var attempt = UUID()
    @State private var closed = false

    var body: some View {
        Group {
            if failed || page?.failure != nil {
                ContentUnavailableView {
                    Label("Preview unavailable", systemImage: "globe")
                } description: {
                    Text("Check that the server is running and that the selected HTTP or HTTPS setting is correct.")
                } actions: {
                    Button("Try again") {
                        stop()
                        failed = false
                        attempt = UUID()
                    }.buttonStyle(.bordered)
                }
            } else if let page {
                PageView(page: page, fullScreen: false)
                    .overlay(alignment: .top) {
                        if page.loading { ProgressView().padding(8).background(.bar, in: .circle) }
                    }
            } else {
                ProgressView("Opening preview…")
            }
        }
        .sheetTitle("Private preview")
        .toolbar {
            ToolbarItem(placement: .principal) {
                VStack(spacing: 1) {
                    Text(verbatim: request.host.profile.name).font(.subheadline.weight(.semibold))
                    Text(verbatim: page?.address ?? request.address).font(.caption).foregroundStyle(.secondary)
                }.lineLimit(1).truncationMode(.middle)
            }
            if let page {
                ToolbarItemGroup(placement: .bottomBar) {
                    Button("Back", systemImage: "chevron.backward") { page.web.goBack() }.disabled(!page.back)
                    Button("Forward", systemImage: "chevron.forward") { page.web.goForward() }.disabled(!page.next)
                    Spacer()
                    Button("Reload", systemImage: "arrow.clockwise") { page.web.reload() }
                        .disabled(page.forward?.active != true)
                }
            }
        }
        .task(id: attempt) {
            guard request.valid, !closed, page == nil else { return }
            do {
                let opened = try await request.start()
                guard !closed, phase != .background, !Task.isCancelled else {
                    opened.stop()
                    return
                }
                page = opened
            } catch { if !Task.isCancelled { failed = true } }
        }
        .onChange(of: request.valid && phase != .background, initial: true) { _, active in
            if !active {
                closed = true
                stop()
                dismiss()
            }
        }
        .onDisappear {
            closed = true
            stop()
        }
    }
    private func stop() {
        page?.stop()
        page = nil
    }
}
