import MoonshipBridge
import SwiftUI

/// A wide screen: the tabs and the terminal in one card, and the panel
/// Changes | Files beside it, which can be put away.
struct WideWorkspace: View {
    @Bindable var host: Computer
    /// The halves of an open foldable: no panel across the hinge.
    let book: Bool
    /// The width of the fold the card must start after.
    var fold: CGFloat = 0
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @AppStorage("wide-panel") private var panel = true
    @Environment(Preferences.self) private var preferences
    @State private var width: CGFloat = 0

    /// The panel stands beside the card only where a terminal keeps
    /// eighty columns; else "+42 −7" opens Changes as a sheet.
    private var room: Bool { !book && width - 336 >= 80 * preferences.type.cellAdvance + 32 }

    var body: some View {
        HStack(spacing: 8) {
            MainArea(host: host, titleAtLeadingEdge: false, wide: room, panel: $panel)
                .clipShape(.rect(cornerRadius: 12))
                .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(Ink.edge.opacity(0.6)) }
            if panel && room, let terminal = host.selectedTerminal, host.profile.mode == .moonship {
                WidePanel(host: host, terminal: terminal)
                    .frame(width: 320)
                    .transition(.move(edge: .trailing))
            }
        }
        .onGeometryChange(for: CGFloat.self) {
            $0.size.width
        } action: {
            width = $0
        }
        .padding(.leading, 8 + fold).padding(.trailing, 8).padding(.vertical, 8)
        .background(theme.backdrop)
        .animation(.snappy, value: panel)
    }
}

/// Changes | Files, as the desktop's panel.
struct WidePanel: View {
    let host: Computer
    let terminal: Terminal

    var body: some View {
        @Bindable var host = host
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 2) {
                segment("Changes", .changes)
                segment("Files", .files)
                Spacer()
            }
            .padding(.horizontal, 2).frame(height: 44)
            switch host.inspectorTool {
            case .changes: ChangesView(host: host, terminal: terminal, inPanel: true).id(terminal.id)
            case .files: ProjectPicker(host: host, terminal: terminal, inInspector: true).id(terminal.id)
            }
        }
    }

    private func segment(_ title: LocalizedStringKey, _ tool: InspectorTool) -> some View {
        let on = host.inspectorTool == tool
        return Button {
            host.inspectorTool = tool
        } label: {
            Text(title).font(.subheadline).foregroundStyle(on ? .primary : Ink.secondary)
                .padding(.horizontal, 11).frame(height: 30)
                .background(on ? Ink.focus : .clear, in: .rect(cornerRadius: 8))
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityIdentifier("panel-" + tool.rawValue)
    }
}
