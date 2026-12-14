import MoonshipBridge
import SwiftUI

/// Inactive panes don't have a live viewer. Read only the first frame of
/// an attach, never present a size, focus, send replies or handle OSC 52.
/// Close each temporary stream before publishing its frame. A thumbnail
/// dies with the overview, even when its terminal is still in the sidebar.
@MainActor @Observable
final class TabSnapshots {
    private final class Read {
        weak var bridge: Bridge?
        weak var terminal: Terminal?
        var ticket: UInt32?
        var timer: Task<Void, Never>?
        var image: Screen?
        var remaining = 0
        init(_ terminal: Terminal, _ bridge: Bridge) {
            self.terminal = terminal
            self.bridge = bridge
        }
    }

    @ObservationIgnored private var queue = [(terminal: Terminal, slot: GridSize?)]()
    @ObservationIgnored private var active = [TerminalID: Read]()
    private(set) var images = [TerminalID: Screen]()
    @ObservationIgnored private var recent = [TerminalID]()

    func show(_ terminal: Terminal, fitting slot: GridSize? = nil) {
        let id = terminal.id
        guard !terminal.raw, !terminal.ready, images[id] == nil,
            active[id] == nil, !queue.contains(where: { $0.terminal.id == id })
        else { return }
        queue.append((terminal, slot))
        pump()
    }

    func hide(_ id: TerminalID) {
        queue.removeAll { $0.terminal.id == id }
        cancel(id)
        pump()
    }

    func reset() {
        queue.removeAll()
        for id in Array(active.keys) { cancel(id) }
        images.removeAll()
        recent.removeAll()
    }

    private func cancel(_ id: TerminalID) {
        guard let read = active.removeValue(forKey: id) else { return }
        read.timer?.cancel()
        if let ticket = read.ticket { read.bridge?.discard(ticket) }
    }

    private func pump() {
        while active.count < 3, !queue.isEmpty {
            let (terminal, slot) = queue.removeFirst()
            let id = terminal.id
            guard let host = terminal.host, host.canInteract, host.terminals[id] === terminal,
                let bridge = host.bridge, bridge.ready, !terminal.ready
            else { continue }
            let read = Read(terminal, bridge)
            active[id] = read
            do {
                read.ticket = try bridge.subscribe(.attach(id)) { [weak self, weak read] reply in
                    guard let self, let read, active[id] === read else { return }
                    if let terminal = read.terminal, terminal.host?.bridge === read.bridge,
                        terminal.host?.terminals[id] === terminal, case .success(let value) = reply
                    {
                        switch value {
                        case .attached(let columns, let rows, let bytes)
                        where
                            columns > 0 && rows > 0 && Int(columns) * Int(rows) <= 24_000 && bytes <= 1 << 20:
                            read.image = Screen(columns, rows)
                            read.remaining = Int(bytes)
                        case .numbered(let first):
                            read.image?.number(first)
                        case .output(let bytes) where bytes.count <= read.remaining:
                            read.image?.feed(bytes)
                            read.remaining -= bytes.count
                        default:
                            read.image = nil
                        }
                        if let image = read.image {
                            guard read.remaining == 0 else { return }
                            cancel(id)
                            if recent.count >= 8 { images[recent.removeFirst()] = nil }
                            recent.append(id)
                            // A sliding pane is already full width. Reflow only
                            // this disposable frame so a cancelled swipe never
                            // changes the size or input modes on the computer.
                            if let slot { image.resize(slot.columns, slot.rows) }
                            images[id] = image
                        }
                    }
                    cancel(id)
                    pump()
                }
                read.timer = Task { [weak self, weak read] in
                    try? await Task.sleep(for: .seconds(3))
                    guard !Task.isCancelled, let self, let read, active[id] === read else { return }
                    cancel(id)
                    pump()
                }
            } catch { cancel(id) }
        }
    }
}

/// One card per desktop tab. A Helper is reachable even when the
/// Sidebar hides it underneath its parent.
struct TerminalTab: Identifiable {
    let id: TerminalID
    let tree: Pane
    let members: [TerminalID]

    /// Visit the same sequence as TerminalList. A split occupies the
    /// position of its first leaf. Helpers follow their parent group.
    static func tabs(_ sidebar: Sidebar) -> [Self] {
        var groups = [TerminalID: Self]()
        var covered = Set<TerminalID>()
        for tree in sidebar.rows.flatMap(\.mobileGroups) {
            let members = tree.ids
            guard let id = members.first else { continue }
            groups[id] = Self(id: id, tree: tree, members: members)
            covered.formUnion(members)
        }
        return sidebar.ordered.compactMap { id in
            if let group = groups[id] { return group }
            guard !covered.contains(id) else { return nil }
            return Self(id: id, tree: .terminal(id), members: [id])
        }
    }
}

/// This is a projection of the split tree. It never edits the computer's
/// tab order, weights, active viewport or terminal size.
struct TabPanes {
    struct Bounds: Equatable {
        let members: [TerminalID]
        let rect: CGRect
    }

    struct Tile: Identifiable, Equatable {
        let id: TerminalID
        let frame: CGRect
    }
    let tiles: [Tile]
    static let gap: CGFloat = 5

    /// Only the visible part of an overflowing card owns touches. The
    /// divider belongs to its adjacent panes, with stable tie breaking.
    static func target(
        at point: CGPoint, frames: [TerminalID: CGRect], clips: [TerminalID: CGRect], selected: TerminalID
    ) -> (id: TerminalID, divider: Bool)? {
        var edges = [TerminalID]()
        for (id, box) in frames {
            guard let clip = clips[id], clip.insetBy(dx: -gap, dy: -gap).contains(point) else { continue }
            let visible = box.intersection(clip)
            if visible.isEmpty { continue }
            // A two-finger midpoint rarely lands inside a five-point
            // separator. Expand it up to a finger width, proportionally
            // less when the tab has many narrow panes.
            let dx = min(22, gap + visible.width * 0.11)
            let dy = min(22, gap + visible.height * 0.11)
            if visible.insetBy(dx: -dx, dy: -dy).contains(point) { edges.append(id) }
        }
        guard let first = edges.min() else { return nil }
        return (edges.contains(selected) ? selected : first, edges.count > 1)
    }

    /// The overview always preserves adjacency. Reserve space for
    /// every branch before distributing the rest by desktop weights.
    static func minimum(_ tree: Pane, diagram: Bool = false) -> CGSize {
        switch tree {
        case .terminal: return diagram ? CGSize(width: 1, height: 1) : CGSize(width: 60, height: 98)
        case .split(let across, let parts, _):
            let gap = diagram ? 1.5 : Self.gap
            let sizes = parts.map { minimum($0, diagram: diagram) }
            let gaps = CGFloat(max(0, sizes.count - 1)) * gap
            let w = sizes.map(\.width)
            let h = sizes.map(\.height)
            return CGSize(
                width: across ? w.reduce(gaps, +) : w.max() ?? 0,
                height: across ? h.max() ?? 0 : h.reduce(gaps, +))
        }
    }

    private static func allocate(_ lengths: [CGFloat], floors: [CGFloat], space: CGFloat) -> [CGFloat] {
        let required = floors.reduce(0, +)
        if required >= space && required > 0 { return floors.map { $0 * space / required } }
        var sizes = Array(repeating: CGFloat.zero, count: lengths.count)
        var left = space
        var weight = lengths.reduce(0, +)
        var open = Array(lengths.indices)
        while let i = open.first(where: { lengths[$0] * left < floors[$0] * weight }) {
            sizes[i] = floors[i]
            left -= floors[i]
            weight -= lengths[i]
            open.removeAll { $0 == i }
        }
        if weight > 0 {
            for i in open { sizes[i] = lengths[i] * left / weight }
        }
        return sizes
    }

    init(_ tree: Pane, size: CGSize, diagram: Bool = false) {
        var result = [Tile]()
        func place(_ node: Pane, _ rect: CGRect) {
            switch node {
            case .terminal(let id):
                result.append(Tile(id: id, frame: rect))
            case .split(let across, let parts, let weights):
                guard !parts.isEmpty else { return }
                let lengths = parts.indices.map { CGFloat($0 < weights.count ? max(1, weights[$0]) : 1) }
                let extent = across ? rect.width : rect.height
                let gap = min(diagram ? 1.5 : Self.gap, extent / (2 * CGFloat(parts.count)))
                let space = max(0, extent - CGFloat(parts.count - 1) * gap)
                let minimums = parts.map { Self.minimum($0, diagram: diagram) }.map { across ? $0.width : $0.height }
                let spans = Self.allocate(lengths, floors: minimums, space: space)
                var origin: CGFloat = 0
                var remaining = space
                for i in parts.indices {
                    let size = max(0, min(remaining, i + 1 == parts.count ? remaining : spans[i]))
                    let child =
                        across
                        ? CGRect(x: rect.minX + origin, y: rect.minY, width: size, height: rect.height)
                        : CGRect(x: rect.minX, y: rect.minY + origin, width: rect.width, height: size)
                    place(parts[i], child)
                    origin += size + gap
                    remaining -= size
                }
            }
        }
        place(tree, CGRect(origin: .zero, size: size))
        tiles = result
    }
}

struct TerminalShelf: View {
    let host: Computer
    let zoom: TerminalZoom
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.accessibilityReduceMotion) private var reduce
    @Environment(Preferences.self) private var prefs

    var body: some View {
        let tabs = TerminalTab.tabs(host.layout)
        GeometryReader { proxy in
            if let split = DisplayDivision.active(in: proxy, minimum: CGSize(width: 185, height: 146)), tabs.count > 1 {
                let cut = (tabs.count + 1) / 2
                let a =
                    split.horizontal
                    ? CGSize(width: split.firstEnd, height: proxy.size.height)
                    : CGSize(width: proxy.size.width, height: split.firstEnd)
                let b =
                    split.horizontal
                    ? CGSize(width: split.length(first: false), height: proxy.size.height)
                    : CGSize(width: proxy.size.width, height: split.length(first: false))
                ZStack(alignment: .topLeading) {
                    grid(tabs.prefix(cut), size: a).frame(width: a.width, height: a.height)
                    grid(tabs.dropFirst(cut), size: b).frame(width: b.width, height: b.height)
                        .offset(
                            x: split.horizontal ? split.secondStart : 0, y: split.horizontal ? 0 : split.secondStart)
                }
            } else {
                grid(tabs[...], size: proxy.size)
            }
        }
    }

    private func grid(_ tabs: ArraySlice<TerminalTab>, size: CGSize) -> some View {
        let count = type.isAccessibilitySize || !host.canShowPanes ? 1 : max(1, min(tabs.count, Int(size.width / 292)))
        let pad: CGFloat = size.width >= 300 ? 14 : 7
        let width = max(1, (size.width - 2 * pad - CGFloat(count - 1) * 14) / CGFloat(count))
        let ideal =
            tabs.count <= count
            ? min(372, max(126, min(width * 0.82, size.height - 86)))
            : min(286, max(122, min(width * 0.65, (size.height - 74) / 2)))
        let focus = host.selected.flatMap { id in tabs.first { $0.members.contains(id) }?.members }
        return ScrollViewReader { reader in
            ScrollView {
                LazyVGrid(
                    columns: Array(repeating: GridItem(.flexible(), spacing: 14, alignment: .top), count: count),
                    spacing: 18
                ) {
                    ForEach(tabs) { tab in
                        card(tab, width: max(1, width - 10), height: ideal).id(tab.members)
                    }
                }
                .padding(.horizontal, pad).padding(.vertical, 12)
            }
            .scrollBounceBehavior(.basedOnSize)
            .accessibilityIdentifier("zoom-tabs")
            .onAppear {
                // A nil anchor moves the viewport only enough to reveal
                // a clipped selection. Already visible cards stay put.
                if let focus { reader.scrollTo(focus) }
            }
        }
    }

    private func card(_ tab: TerminalTab, width: CGFloat, height: CGFloat) -> some View {
        let selected = host.selected.flatMap { tab.members.contains($0) ? $0 : nil }
        let current = selected ?? tab.id
        let split = tab.members.count > 1
        let floor = TabPanes.minimum(tab.tree)
        let size = CGSize(width: max(width, floor.width), height: max(height, floor.height))
        let tiles = TabPanes(tab.tree, size: size).tiles
        let action = split && host.canShowPanes
        let top = action && (type.isAccessibilitySize || size.height > height)
        let panes = ZStack(alignment: .topLeading) {
            ForEach(tiles) { tile in
                let r = tile.frame
                pane(tile.id, selected: selected == tile.id, size: r.size)
                    .opacity(zoom.paths.contains { $0.id == tile.id } ? 0 : 1)
                    .frame(width: r.width, height: r.height)
                    .offset(x: r.minX, y: r.minY)
                    .id(tile.id)
            }
        }
        .frame(width: size.width, height: size.height, alignment: .topLeading)

        return VStack(spacing: 5) {
            if top { showSplit(tab, current: current) }
            Group {
                if size.width <= width {
                    panes
                } else {
                    ScrollViewReader { reader in
                        ScrollView(.horizontal) { panes }
                            .frame(width: width, height: size.height)
                            .onAppear {
                                if let selected { reader.scrollTo(selected, anchor: .center) }
                            }
                    }
                }
            }
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("zoom-group-\(tab.id)")
            .onGeometryChange(for: TabPanes.Bounds.self) {
                TabPanes.Bounds(members: tab.members, rect: $0.frame(in: .global))
            } action: { bounds in
                for id in bounds.members { zoom.clips[id] = bounds.rect }
            }
            .onDisappear {
                for id in tab.members { zoom.clips[id] = nil }
            }
            if action && !top { showSplit(tab, current: current) }
        }
        .padding(5)
        .background(theme.sheet.opacity(0.74), in: .rect(cornerRadius: 19))
        .overlay {
            RoundedRectangle(cornerRadius: 19).strokeBorder(
                selected == nil ? theme.muted.opacity(0.23) : theme.tint.opacity(0.8),
                lineWidth: selected == nil ? 1 : 1.6
            )
            .allowsHitTesting(false)
        }
    }

    private func showSplit(_ tab: TerminalTab, current: TerminalID) -> some View {
        let tint = theme.tint
        return Button {
            zoom.choose(current, split: true, on: host, reduce: reduce)
        } label: {
            HStack(spacing: 7) {
                Canvas { ctx, size in
                    for tile in TabPanes(tab.tree, size: size, diagram: true).tiles {
                        let box = Path(roundedRect: tile.frame, cornerRadius: 1.5)
                        ctx.fill(box, with: .color(tint.opacity(tile.id == current ? 0.95 : 0.46)))
                    }
                }.frame(width: 31, height: 22).accessibilityHidden(true)
                Text("Show split").font(.subheadline.weight(.medium)).fixedSize(horizontal: false, vertical: true)
                Text(verbatim: String(tab.members.count)).font(.caption.weight(.semibold))
                    .frame(minWidth: 22, minHeight: 22).background(theme.tint.opacity(0.13), in: .capsule)
                Spacer(minLength: 0)
                Image(systemName: "arrow.up.left.and.arrow.down.right").font(.caption.weight(.medium))
            }.foregroundStyle(theme.tint).padding(.horizontal, 10)
                .frame(maxWidth: .infinity, minHeight: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("zoom-split-\(tab.id)")
        .disabled(!host.canShowPanes)
    }

    private func pane(_ id: TerminalID, selected: Bool, size: CGSize) -> some View {
        let facts = host.facts[id] ?? Facts(id: id)
        let accent = facts.attentionStatus.isEmpty ? theme.tint : facts.accent
        return Button {
            zoom.choose(id, split: false, on: host, reduce: reduce)
        } label: {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 6) {
                    if size.width >= 174 {
                        Image(systemName: selected ? "checkmark.circle.fill" : facts.glyph)
                            .font(.caption.weight(.medium)).foregroundStyle(selected ? theme.tint : accent)
                    }
                    Text(verbatim: facts.displayName).lineLimit(1).truncationMode(.middle)
                        .font((size.width < 115 ? Font.caption : Font.subheadline).weight(.semibold))
                        .minimumScaleFactor(0.76)
                        .foregroundStyle(selected ? theme.tint : .primary)
                    Spacer(minLength: 0)
                }
                .padding(.leading, size.width >= 115 ? 10 : 4)
                .padding(.trailing, size.width >= 122 && host.online ? 42 : 4)
                .frame(height: min(44, size.height))
                .background(selected ? theme.tint.opacity(0.17) : theme.muted.opacity(0.07))
                if size.height > 55 {
                    if let terminal = host.terminals[id], let screen = zoom.snapshots.images[id] ?? terminal.visible,
                        Int(screen.columns) * Int(screen.rows) <= 24_000
                    {
                        TerminalMiniature(
                            terminal: terminal, theme: theme, type: prefs.type, fit: true,
                            snapshot: zoom.snapshots.images[id]
                        )
                        .padding(7).accessibilityHidden(true)
                    } else {
                        VStack(alignment: .leading, spacing: 7) {
                            if !facts.message.isEmpty { Text(verbatim: facts.message).lineLimit(2).font(.subheadline) }
                            Text(verbatim: facts.subtitle).lineLimit(2).font(.caption).foregroundStyle(accent)
                        }
                        .multilineTextAlignment(.leading).padding(10)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    }
                }
            }
            .dynamicTypeSize(...DynamicTypeSize.xxLarge)
            .frame(width: size.width, height: size.height, alignment: .top)
            .background(theme.sheet).clipShape(.rect(cornerRadius: 14))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: facts.displayName + ", " + facts.subtitle))
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityIdentifier("zoom-terminal-\(id)")
        .overlay(alignment: .topTrailing) {
            if host.online && size.width >= 122 && size.height >= 60 {
                CloseTerminalButton(host: host, id: id, context: "zoom")
            }
        }
        .onGeometryChange(for: CGRect.self) {
            $0.frame(in: .global)
        } action: { frame in
            zoom.frames[id] = frame
            zoom.prepare(on: host)
        }
        .onChange(of: zoom.showShelf, initial: true) { _, showing in
            if showing, let terminal = host.terminals[id] { zoom.snapshots.show(terminal) }
        }
        .onDisappear {
            zoom.frames[id] = nil
            zoom.snapshots.hide(id)
        }
    }
}
