import MoonshipBridge
import SwiftUI

/// A preview is owned by its tab. A reused terminal number or a new
/// listener on the same port never becomes the target of an earlier tap.
@MainActor struct PreviewPort: Identifiable {
    let page: Page
    let browser: Browser
    let terminal: TerminalID?
    let forward: PortForward
    let id: UUID

    init?(page: Page, browser: Browser, terminal: TerminalID?) {
        guard !page.stopped, let forward = page.forward, forward.localPort != 0 else { return nil }
        self.id = page.id
        self.page = page
        self.browser = browser
        self.terminal = terminal
        self.forward = forward
    }

    func source(on host: Computer) -> String {
        if let terminal {
            return host.facts[terminal]?.displayName ?? "#\(terminal)"
        }
        return String(localized: "Browser")
    }

    func matches(_ search: CommandSearch, on host: Computer) -> Bool {
        // Keep credentials, URLs and query parameters out of the index.
        search.matches(
            host.profile, localPort: forward.localPort, remotePort: forward.remotePort,
            context: "\(source(on: host)) \(page.label) browser preview tarayıcı önizleme")
    }

    func isCurrent(on host: Computer, in fleet: Fleet) -> Bool {
        guard !fleet.locked, fleet.computers.contains(where: { $0 === host }),
            !page.stopped, page.forward === forward, forward.localPort > 0,
            browser.pages.contains(where: { $0 === page })
        else { return false }
        if let terminal { return host.terminals[terminal]?.browser === browser }
        return host.previewPorts.contains { $0.page === page && $0.terminal == nil }
    }
}

struct PortAddressButton: View {
    let forward: PortForward
    let valid: () -> Bool
    @State private var copied = false
    @Environment(\.theme) private var theme

    var body: some View {
        let address = "127.0.0.1:\(forward.localPort)"
        Button {
            guard forward.localPort > 0, valid() else { return }
            UIPasteboard.general.string = address
            copied = true
        } label: {
            Label(copied ? "Copied" : "Copy address", systemImage: copied ? "checkmark" : "doc.on.doc")
        }
        .foregroundStyle(theme.tint)
        .accessibilityValue(Text(verbatim: address))
        .task(id: copied) {
            guard copied else { return }
            try? await Task.sleep(for: .seconds(2))
            if !Task.isCancelled { copied = false }
        }
    }
}

struct PreviewPortRows: View {
    let host: Computer
    let previews: [PreviewPort]
    var narrow = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var closing: PreviewPort?

    var body: some View {
        Text("Browser previews").font(.subheadline.weight(.semibold)).foregroundStyle(theme.muted)
            .accessibilityAddTraits(.isHeader)
        ForEach(previews) { entry in row(entry) }
            .alert(
                "Close this preview?",
                isPresented: Binding(
                    get: { closing != nil }, set: { if !$0 { closing = nil } }), presenting: closing
            ) { entry in
                Button("Close tab", role: .destructive) {
                    if entry.isCurrent(on: host, in: fleet) { entry.browser.close(entry.page) }
                }
                Button("Cancel", role: .cancel) {}
            } message: { entry in
                Text(
                    verbatim: "\(host.profile.name) · \(entry.page.label) · :\(entry.forward.remotePort)\n\n"
                        + String(
                            localized:
                                "This closes the tab and its private port. Unsaved changes in the tab will be lost."))
            }
    }

    private func show(_ entry: PreviewPort) {
        guard entry.isCurrent(on: host, in: fleet) else { return }
        if let terminal = entry.terminal {
            fleet.showPage(entry.page, in: host, terminal: terminal)
        } else if host.browser === entry.browser {
            fleet.show(host)
            entry.browser.selected = entry.id
            fleet.panel = .browser(host.id)
        }
    }

    private func row(_ entry: PreviewPort) -> some View {
        let forward = entry.forward
        let address = "127.0.0.1:\(forward.localPort)"
        let reachable = entry.terminal != nil || host.browser === entry.browser
        let caption = entry.source(on: host)
        let stacked = narrow || type >= .xLarge
        let layout =
            stacked ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 6))
        return layout {
            Button {
                show(entry)
            } label: {
                VStack(alignment: .leading, spacing: 5) {
                    HStack(spacing: 6) {
                        Text(verbatim: entry.page.label).font(.subheadline.weight(.semibold)).lineLimit(2)
                            .truncationMode(.middle)
                        if reachable {
                            Image(systemName: "arrow.up.right").font(.caption.weight(.semibold)).foregroundStyle(
                                theme.tint
                            )
                            .accessibilityHidden(true)
                        }
                    }
                    HStack(spacing: 5) {
                        if !type.isAccessibilitySize {
                            Image(systemName: entry.terminal == nil ? "globe" : "terminal").accessibilityHidden(true)
                        }
                        Text(verbatim: caption).lineLimit(type.isAccessibilitySize ? nil : 2)
                            .truncationMode(.middle).fixedSize(horizontal: false, vertical: true)
                    }.font(.caption).foregroundStyle(theme.muted)
                    let direction =
                        stacked
                        ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2))
                        : AnyLayout(HStackLayout(spacing: 5))
                    direction {
                        Text("Local \(String(forward.localPort))")
                        if !stacked { Image(systemName: "arrow.right").accessibilityHidden(true) }
                        Text("Remote \(String(forward.remotePort))")
                    }.font(.caption.monospacedDigit().weight(.medium)).foregroundStyle(theme.tint)
                        .fixedSize(horizontal: false, vertical: true)
                    if !host.online || !forward.active {
                        Label("Port reserved", systemImage: "pause.circle").font(.caption).foregroundStyle(theme.muted)
                    }
                }.frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).contentShape(.rect)
            }.buttonStyle(.plain).disabled(!reachable)
                .accessibilityValue(Text(verbatim: address))
                .accessibilityHint("Return to tab")
                .accessibilityIdentifier("preview-port-tab")
            HStack(spacing: stacked ? 20 : 8) {
                PortAddressButton(forward: forward) { entry.isCurrent(on: host, in: fleet) }
                    .accessibilityIdentifier("preview-port-copy")
                Button("Close preview", systemImage: "xmark.circle", role: .destructive) {
                    closing = entry
                }.accessibilityValue(Text(verbatim: host.profile.name + " · " + entry.page.label))
                    .accessibilityIdentifier("preview-port-close").foregroundStyle(StatusInk.error.color)
            }.buttonStyle(IconAction()).labelStyle(.iconOnly)
        }
    }
}
