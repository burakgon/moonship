import SwiftUI

/// The workspace's tabs as one slim strip, for the bar's row (or the cover's
/// first row): each tab its sign and its name, the open one on a field plane
/// of its own. It scrolls; the tab it cuts at the end fades out, and the open
/// tab is brought to the middle. A long press offers Rename and Close, or
/// the caller's own menu of the tab.
///
/// The session's strip (`TabStrip`) draws the workspace's tabs with it.
struct TabChips<ID: Hashable>: View {
    struct Item: Identifiable {
        let id: ID
        /// The tab's name as the person sees it.
        var title: String
        var sign: StatusGlyph.State = .idle
        /// A terminal without an agent: a terminal's symbol instead of a sign.
        var shell = false
        /// The accessibility identifier the tests find it by ("workspace-tab-<id>").
        var testID: String?
        /// A symbol of its own in place of the sign, as a file open in a tab has.
        var symbol: String?
        /// What goes on there, which VoiceOver says after the name.
        var value: String?
    }

    let tabs: [Item]
    @Binding var selected: ID
    var rename: ((ID) -> Void)?
    var close: ((ID) -> Void)?
    /// What a long press offers where a tab has more than Rename and Close.
    var menu: ((ID) -> AnyView)?

    init(
        tabs: [Item], selected: Binding<ID>, rename: ((ID) -> Void)? = nil, close: ((ID) -> Void)? = nil,
        menu: ((ID) -> AnyView)? = nil
    ) {
        self.tabs = tabs
        self._selected = selected
        self.rename = rename
        self.close = close
        self.menu = menu
    }

    var body: some View {
        ScrollViewReader { reader in
            strip
                .onAppear { reader.scrollTo(selected, anchor: .center) }
                .onChange(of: selected) { _, now in
                    withAnimation { reader.scrollTo(now, anchor: .center) }
                }
                // A bar lays its item out more than once, and a tab may come or
                // go beside the open one: it is brought to the middle again.
                .onGeometryChange(for: CGFloat.self) {
                    $0.size.width
                } action: { _ in
                    reader.scrollTo(selected, anchor: .center)
                }
                .onChange(of: tabs.map(\.id)) {
                    reader.scrollTo(selected, anchor: .center)
                }
        }
    }

    private var strip: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 2) {
                ForEach(tabs) { chip($0) }
            }
        }
        .scrollIndicators(.hidden)
        .frame(maxWidth: .infinity, alignment: .leading)
        // The tab it cuts fades out instead of ending at an edge.
        .mask {
            HStack(spacing: 0) {
                Rectangle()
                LinearGradient(colors: [.black, .clear], startPoint: .leading, endPoint: .trailing)
                    .frame(width: 20)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Tabs"))
    }

    private func chip(_ tab: Item) -> some View {
        let on = selected == tab.id
        return Button {
            selected = tab.id
        } label: {
            HStack(spacing: 5) {
                if let symbol = tab.symbol {
                    Image(systemName: symbol).font(.caption).accessibilityHidden(true)
                } else if tab.shell {
                    Image(systemName: "apple.terminal").font(.caption).accessibilityHidden(true)
                } else {
                    StatusGlyph(state: tab.sign, size: 13)
                }
                Text(verbatim: tab.title)
                    .font(.footnote.weight(on ? .semibold : .regular))
                    .lineLimit(1)
            }
            .foregroundStyle(on ? .primary : .secondary)
            .padding(.horizontal, 10).frame(minHeight: 28)
            .background(on ? AnyShapeStyle(Plane.field) : AnyShapeStyle(.clear), in: .capsule)
            // A slim tab is still a whole touch target tall.
            .frame(minHeight: 36).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityValue(Text(verbatim: tab.value ?? ""))
        .accessibilityAddTraits(on ? .isSelected : [])
        .identified(tab.testID)
        .id(tab.id)
        .contextMenu {
            if let menu {
                menu(tab.id)
            } else {
                if let rename {
                    Button("Rename Tab…", systemImage: "pencil") { rename(tab.id) }
                }
                if let close {
                    Button("Close Tab", systemImage: "xmark", role: .destructive) { close(tab.id) }
                }
            }
        }
    }
}
