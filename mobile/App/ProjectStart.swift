import SwiftUI

/// Suggestions come from text already on the selected terminal. Never scan
/// a host, open a connection, or keep a path, query string or login token.
struct LocalPreview: Identifiable, Equatable {
    let origin: String
    let port: Int
    var id: String { origin }

    private static let pattern = try? NSRegularExpression(
        pattern:
            #"(?i)(?<![a-z0-9_.@?:/=\-])(?:(https?)://)?(localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1?\]):([0-9]{1,5})(?=[/?#\s,;!"')\]}]|$)"#
    )

    static func suggestions(in screen: String) -> [Self] {
        guard let pattern else { return [] }
        let sample = String(decoding: screen.utf8.suffix(32768), as: UTF8.self)
        let text = sample as NSString
        let matches = pattern.matches(in: sample, range: NSRange(location: 0, length: text.length))
        var results = [Self]()
        var seen = Set<String>()
        for hit in matches.reversed() {
            guard let port = Int(text.substring(with: hit.range(at: 3))), (1...65535).contains(port) else { continue }
            let scheme =
                hit.range(at: 1).location == NSNotFound ? "http" : text.substring(with: hit.range(at: 1)).lowercased()
            let origin = scheme + "://localhost:" + String(port)
            guard seen.insert(origin).inserted else { continue }
            results.append(Self(origin: origin, port: port))
            if results.count == 4 { break }
        }
        return results
    }
}

struct ProjectStart: View {
    let host: Computer
    let browser: Browser
    @Environment(\.theme) private var theme
    @State private var found = [LocalPreview]()
    @State private var searching = false
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack(spacing: 14) {
                Image(systemName: "safari.fill")
                    .font(.system(size: 36, weight: .medium))
                    .foregroundStyle(theme.tint.gradient)
                    .frame(width: 54, height: 54)
                    .background(theme.tint.opacity(0.12), in: .rect(cornerRadius: 17))
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 4) {
                    Text("Preview a project").font(.title2.bold())
                    Text(verbatim: host.profile.name).foregroundStyle(.secondary).font(.subheadline)
                        .lineLimit(1).truncationMode(.middle)
                }
            }
            if found.isEmpty {
                Text(
                    "Enter a port to preview a server on your computer. Use a full URL for a public site."
                )
                .font(.subheadline).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } else {
                VStack(spacing: 0) {
                    HStack {
                        Text("From this terminal").font(.subheadline.weight(.semibold))
                        Spacer()
                        Button("Refresh", systemImage: "arrow.clockwise", action: refresh)
                            .labelStyle(.iconOnly).buttonStyle(IconAction())
                    }
                    VStack(spacing: 0) {
                        ForEach(found) { server in
                            if server != found.first { Divider().padding(.leading, 46) }
                            Button {
                                browser.visit(server.origin)
                            } label: {
                                HStack(spacing: 12) {
                                    Image(systemName: "terminal").foregroundStyle(theme.tint).frame(width: 24)
                                    Text(verbatim: server.origin)
                                        .font(.system(.subheadline, design: .monospaced))
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                    Image(systemName: "arrow.up.right").font(.footnote.weight(.semibold))
                                        .foregroundStyle(.secondary)
                                }.padding(.horizontal, 14).frame(minHeight: 54).contentShape(.rect)
                            }.buttonStyle(.plain)
                                .accessibilityIdentifier("terminal-preview-" + String(server.port))
                        }
                    }.background(.quinary, in: .rect(cornerRadius: 18))
                    Text("Open the port only. Paths and query strings stay in the terminal.")
                        .font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading).padding(.top, 8)
                }
            }
            if host.canInteract {
                Button("Find development servers", systemImage: "server.rack") { searching = true }
                    .accessibilityIdentifier("browser-find-servers")
            }
            let layout =
                type.isAccessibilitySize ? AnyLayout(VStackLayout(spacing: 8)) : AnyLayout(HStackLayout(spacing: 8))
            layout {
                ForEach([3000, 5173, 8080], id: \.self) { port in
                    Button {
                        browser.visit(String(port))
                    } label: {
                        Text(verbatim: String(port)).font(.body.monospacedDigit()).frame(
                            maxWidth: .infinity, minHeight: 33)
                    }.buttonStyle(.bordered).buttonBorderShape(.capsule)
                }
            }
        }
        .sheet(isPresented: $searching) {
            NavigationStack {
                DevelopmentServers(hosts: [host]) { _, origin in
                    searching = false
                    browser.visit(origin)
                }
            }
        }
        .onChange(of: host.selected, initial: true) { _, _ in refresh() }
    }

    private func refresh() {
        guard let screen = host.selectedTerminal?.visible, screen.columns > 0, screen.rows > 0 else {
            found = []
            return
        }
        let start = CellPoint(row: screen.rows - min(screen.rows, 80), col: 0)
        let end = CellPoint(row: screen.rows - 1, col: screen.columns - 1)
        found = LocalPreview.suggestions(in: screen.copy(start, end))
    }
}
