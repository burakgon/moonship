import SwiftUI

/// A tab's sign, the same in the strip and at the head of its pane: how it
/// goes; where nothing is to be told the agent's mark, or a terminal's symbol.
struct TabSign: View {
    var sign: StatusGlyph.State = .idle
    var agent: String?
    var shell = false
    var symbol: String?

    var body: some View {
        if let symbol {
            Image(systemName: symbol).font(.caption).accessibilityHidden(true)
        } else if shell {
            Image(systemName: "apple.terminal").font(.caption).accessibilityHidden(true)
        } else if sign != .idle {
            StatusGlyph(state: sign, size: 13)
        } else if let agent {
            ListMark(program: agent, size: 13)
        }
    }
}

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
        /// The agent there, whose mark stands where nothing is to be told.
        var agent: String?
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
    /// Whether tabs stand past the strip's two ends, out of sight.
    @State private var past = Past()

    private struct Past: Equatable {
        var start = false
        var end = false
    }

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
            .background { KeepsSwipes() }
        }
        .scrollIndicators(.hidden)
        .onScrollGeometryChange(for: Past.self) { view in
            Past(
                start: view.contentOffset.x > 1,
                end: view.contentOffset.x + view.containerSize.width < view.contentSize.width - 1)
        } action: { _, now in
            withAnimation(.easeOut(duration: 0.15)) { past = now }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        // The tab it cuts fades out instead of ending at an edge.
        .mask {
            HStack(spacing: 0) {
                fade(from: past.start ? .clear : .black, to: .black)
                Rectangle()
                fade(from: .black, to: past.end ? .clear : .black)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Tabs"))
    }

    private func fade(from: Color, to: Color) -> some View {
        LinearGradient(colors: [from, to], startPoint: .leading, endPoint: .trailing).frame(width: 20)
    }

    private func chip(_ tab: Item) -> some View {
        let on = selected == tab.id
        return Button {
            selected = tab.id
        } label: {
            HStack(spacing: 5) {
                TabSign(sign: tab.sign, agent: tab.agent, shell: tab.shell, symbol: tab.symbol)
                Text(verbatim: tab.title)
                    .font(.footnote.weight(on ? .semibold : .regular))
                    .lineLimit(1)
            }
            .foregroundStyle(on ? Color.primary : Ink.secondary)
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

/// Behind what scrolls sideways: a finger that pulls it to the right turns
/// it back, and never the page. The system's back swipe starts anywhere on a
/// page, and in a bar it does not wait for what scrolls there.
private struct KeepsSwipes: UIViewRepresentable {
    func makeUIView(context: Context) -> UIView { Finder() }
    func updateUIView(_ view: UIView, context: Context) {}

    private final class Finder: UIView {
        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard window != nil else { return }
            isUserInteractionEnabled = false
            var next: UIResponder? = superview
            var pan: UIPanGestureRecognizer?
            while let responder = next {
                if pan == nil { pan = (responder as? UIScrollView)?.panGestureRecognizer }
                if let pan, let back = (responder as? UINavigationController)?.interactiveContentPopGestureRecognizer {
                    back.require(toFail: pan)
                }
                next = responder.next
            }
        }
    }
}
