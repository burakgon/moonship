import MoonshipBridge
import SwiftUI

/// Both the keyboard and the Duo hinge change the available geometry.
/// Keep the grid in a stable SwiftUI slot and keep the WKWebView on its
/// Page, even while the preview is tucked away on a compact screen.
struct Workspace: View {
    let node: Pane
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(Preferences.self) private var preferences
    @Environment(TerminalZoom.self) private var zoom
    @State private var movement: CGFloat = 0

    private var presentsSheet: Bool {
        if case .browser = fleet.panel { return true }
        return false
    }

    var body: some View {
        let browser = host.browser
        let attached =
            !host.fullScreen && browser.dockedTo != nil && browser.dockedTo == host.selected && browser.current != nil
        GeometryReader { proxy in
            let size = proxy.size
            let divided = DisplayDivision.active(in: proxy, minimum: PaneFrames.minimum) != nil
            let fold = attached ? DisplayDivision.active(in: proxy, minimum: CGSize(width: 235, height: 162)) : nil
            let dock = fold?.dock(leading: browser.dock.leading) ?? DockSize.placement(browser.dock, in: size)
            let horizontal = dock.horizontal
            let leading = dock.leading
            let length = horizontal ? size.width : size.height
            let show = attached && !presentsSheet && (fold != nil || DockSize.fits(dock, in: size))
            let split = DockSize(
                length: length, share: browser.share, movement: movement, leading: leading, horizontal: horizontal)
            let preview = fold?.length(first: leading) ?? split.preview
            let gap = fold.map { $0.secondStart - $0.firstEnd } ?? 9
            let space = show ? preview + gap : 0
            let offset = leading ? 0 : max(0, length - preview)
            ZStack(alignment: .topLeading) {
                PaneGroup(node: node, host: host, multiple: node.ids.count > 1)
                    .padding(.horizontal, node.ids.count > 1 ? 5 : 0)
                    .frame(
                        width: max(1, size.width - (horizontal ? space : 0)),
                        height: max(1, size.height - (horizontal ? 0 : space))
                    )
                    .clipped()
                    .opacity(zoom.paths.isEmpty ? 1 : 0)
                    .onGeometryChange(for: CGRect.self) {
                        $0.frame(in: .global)
                    } action: {
                        zoom.workspace = $0
                    }
                    .onGeometryChange(for: DisplayDivision?.self) {
                        DisplayDivision.active(in: $0, minimum: PaneFrames.minimum)
                    } action: {
                        zoom.division = $0
                    }
                    .onChange(of: preferences.type.cellAdvance, initial: true) { _, value in zoom.advance = value }
                    .offset(x: horizontal && leading ? space : 0, y: !horizontal && leading ? space : 0)
                if show {
                    BrowserView(host: host, embedded: true)
                        .background(theme.sheet)
                        .clipShape(.rect(cornerRadius: 16))
                        .frame(width: horizontal ? preview : size.width, height: horizontal ? size.height : preview)
                        .offset(x: horizontal ? offset : 0, y: horizontal ? 0 : offset)
                        .transition(.opacity)
                    if fold == nil {
                        handle(horizontal: horizontal, length: length, leading: leading)
                            .frame(width: horizontal ? 22 : size.width, height: horizontal ? size.height : 22)
                            .offset(
                                x: horizontal ? (leading ? space - 15.5 : offset - 15.5) : 0,
                                y: horizontal ? 0 : (leading ? space - 15.5 : offset - 15.5))
                    }
                } else if attached && !presentsSheet {
                    Button {
                        fleet.panel = .browser(host.id)
                    } label: {
                        Image(systemName: "safari").frame(width: 38, height: 38).accessibilityLabel("Open preview")
                    }
                    .buttonStyle(.glass).buttonBorderShape(.circle)
                    .padding(10).frame(width: size.width, height: size.height, alignment: .bottomTrailing)
                }
            }.frame(width: size.width, height: size.height, alignment: .topLeading)
                .onChange(of: show ? dock : nil, initial: true) { _, position in browser.visibleDock = position }
                .onChange(of: divided, initial: true) { _, fixed in host.fixedDivision = fixed }
                .onDisappear {
                    host.fixedDivision = false
                    browser.visibleDock = nil
                }
                .onChange(of: show && horizontal && size.width - space < 580, initial: true) { _, tight in
                    if host.limitedByPreview != tight {
                        host.limitedByPreview = tight
                        host.reconcile()
                    }
                }
        }
    }

    private func handle(horizontal: Bool, length: CGFloat, leading: Bool) -> some View {
        ZStack {
            Color.clear
            Capsule().fill(movement == 0 ? theme.muted.opacity(0.65) : theme.tint)
                .frame(width: horizontal ? 3 : 40, height: horizontal ? 40 : 3)
        }.contentShape(.rect)
            .gesture(
                DividerDrag(horizontal: horizontal, movement: $movement) { distance in
                    let size = DockSize(
                        length: length, share: host.browser.share, movement: distance, leading: leading,
                        horizontal: horizontal)
                    host.browser.share = size.preview / max(1, length - 9)
                }
            )
            .onDisappear { movement = 0 }
            .onTapGesture(count: 2) { host.browser.share = 0.48 }
            .accessibilityElement().accessibilityLabel("Resize preview")
            .accessibilityAdjustableAction { direction in
                host.browser.share = min(0.8, max(0.2, host.browser.share + (direction == .increment ? 0.05 : -0.05)))
            }
    }
}

struct DockSize {
    let preview: CGFloat
    static func fits(_ position: Browser.Dock, in size: CGSize) -> Bool {
        position.horizontal ? size.width >= 635 && size.height >= 210 : size.height >= 500 && size.width >= 310
    }
    static func placement(_ requested: Browser.Dock, in size: CGSize) -> Browser.Dock {
        if fits(requested, in: size) { return requested }
        if fits(.bottom, in: size) { return .bottom }
        if fits(.right, in: size) { return .right }
        return requested
    }
    init(length: CGFloat, share: Double, movement: CGFloat, leading: Bool, horizontal: Bool) {
        let available = max(0, length - 9)
        let minimum = min(available / 2, horizontal ? 292 : 202)
        let desired = available * share + (leading ? movement : -movement)
        preview = min(available - minimum, max(minimum, desired))
    }
}
