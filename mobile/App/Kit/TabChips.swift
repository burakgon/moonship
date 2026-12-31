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

/// Tabs in one line. Each is as wide as it is while all of them fit into what
/// is seen of the line. Where they do not, the longest give way first, and no
/// more than it takes for every tab to stay in sight. Only a line that scrolls
/// even so holds each to a measure, which leaves the beginning of the next one
/// in sight. Android's strip goes by the same rule (`nameRoom`).
struct TabLine: Layout {
    /// What is seen of the line at once; nothing until it is known.
    let room: CGFloat?
    /// How wide each may be in a line that scrolls.
    let measure: CGFloat
    private static let between: CGFloat = 2
    /// What the open tab leaves of the line to those on both sides of it.
    private static let next: CGFloat = 72

    /// How wide one of `tabs` may be in a line that has `room` for them.
    static func most(_ tabs: [CGFloat], room: CGFloat, least: CGFloat) -> CGFloat {
        var left = room
        for (at, tab) in tabs.sorted().enumerated() {
            let each = left / CGFloat(tabs.count - at)
            // A hair of what was measured is no reason to cut a name.
            if tab > each + 0.5 { return max(each, least) }
            left -= tab
        }
        return .infinity
    }

    private func sizes(_ tabs: Subviews) -> [CGSize] {
        let whole = tabs.map { $0.sizeThatFits(.unspecified) }
        guard let room else { return whole }
        let most = Self.most(
            whole.map(\.width), room: room - Self.between * CGFloat(max(0, tabs.count - 1)),
            least: max(92, min(measure, room - Self.next)))
        return zip(tabs, whole).map { tab, size in
            size.width > most ? tab.sizeThatFits(ProposedViewSize(width: most, height: nil)) : size
        }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = sizes(subviews)
        return CGSize(
            width: sizes.map(\.width).reduce(0, +) + Self.between * CGFloat(max(0, sizes.count - 1)),
            height: sizes.map(\.height).max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX
        for (tab, size) in zip(subviews, sizes(subviews)) {
            tab.place(at: CGPoint(x: x, y: bounds.midY), anchor: .leading, proposal: ProposedViewSize(size))
            x += size.width + Self.between
        }
    }
}

/// The workspace's tabs as one slim strip, for the bar's row (or the cover's
/// first row): each tab its sign and its name, the open one on a field plane
/// of its own. A long name is cut in its middle, so that both its ends are
/// read. The line scrolls; the tab it cuts at the end fades out, and the open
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
        /// There is something to be looked at, which `value` tells: a dot
        /// after the name.
        var news = false
        /// It is on a branch of its own, whose sign stands before the name.
        var branch = false
        /// The number that leads to it with ⌘, in place of its sign while that is held.
        var number: Int?
    }

    let tabs: [Item]
    @Binding var selected: ID
    var rename: ((ID) -> Void)?
    var close: ((ID) -> Void)?
    /// What a long press offers where a tab has more than Rename and Close.
    var menu: ((ID) -> AnyView)?
    /// Whether tabs stand past the strip's two ends, out of sight.
    @State private var past = Past()
    /// How much is seen of it at once.
    @State private var room: CGFloat?
    /// A finger moved it since the open tab was brought to the middle.
    @State private var moved = false
    @ScaledMetric(relativeTo: .footnote) private var measure: CGFloat = 200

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
            let bring = {
                moved = false
                reader.scrollTo(selected, anchor: .center)
            }
            strip
                .onAppear(perform: bring)
                .onChange(of: selected) { withAnimation { bring() } }
                // A bar lays its item out more than once, and a tab may come or
                // go beside the open one: it is brought to the middle again.
                .onGeometryChange(for: CGFloat.self) {
                    $0.size.width
                } action: {
                    room = $0
                }
                .onChange(of: room) { bring() }
                .onChange(of: tabs.map(\.id)) { bring() }
                // A new chat gets its name while it is open: grown by that, it
                // would stand half past the end.
                .onChange(of: tabs.first { $0.id == selected }?.title) { if !moved { bring() } }
                .onScrollPhaseChange { _, phase in if phase == .interacting { moved = true } }
        }
    }

    private var strip: some View {
        ScrollView(.horizontal) {
            TabLine(room: room, measure: measure) {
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
                if let number = tab.number {
                    Text(verbatim: String(number)).font(.caption2.weight(.bold).monospacedDigit())
                        .frame(width: 16, height: 16).background(Ink.chip, in: .rect(cornerRadius: 4))
                        .accessibilityHidden(true)
                } else {
                    TabSign(sign: tab.sign, agent: tab.agent, shell: tab.shell, symbol: tab.symbol)
                }
                if tab.branch { ListMark(program: nil, branch: true, size: 13).foregroundStyle(Ink.secondary) }
                Text(verbatim: tab.title)
                    .font(.footnote.weight(on ? .semibold : .regular))
                    .lineLimit(1).truncationMode(.middle)
                if tab.news { Circle().fill(Brand.blue).frame(width: 7, height: 7).accessibilityHidden(true) }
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
