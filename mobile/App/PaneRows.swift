import MoonshipBridge
import SwiftUI

/// Equal-sized rows are a local fallback when the desktop split tree
/// would leave a pane narrower than its own controls. The final row uses
/// the entire remaining width. The computer's weights never change.
struct PaneRows {
    struct Item: Identifiable, Equatable {
        let id: TerminalID
        let frame: CGRect
    }

    let items: [Item]
    let height: CGFloat
    static let gap: CGFloat = 5

    init(_ ids: [TerminalID], in size: CGSize, minimum: CGSize = PaneFrames.minimum) {
        guard !ids.isEmpty, size.width > 0, size.height > 0 else {
            items = []
            height = 0
            return
        }
        let gap = Self.gap
        let columns = min(ids.count, max(1, Int((size.width + gap) / (minimum.width + gap))))
        let rows = (ids.count + columns - 1) / columns
        let h = max(minimum.height, (size.height - CGFloat(rows - 1) * gap) / CGFloat(rows))
        height = h * CGFloat(rows) + CGFloat(rows - 1) * gap
        items = ids.enumerated().map { index, id in
            let row = index / columns
            let count = min(columns, ids.count - row * columns)
            let w = (size.width - CGFloat(count - 1) * gap) / CGFloat(count)
            return Item(
                id: id,
                frame: CGRect(
                    x: CGFloat(index % columns) * (w + gap), y: CGFloat(row) * (h + gap),
                    width: w, height: h))
        }
    }
}

/// Evaluate the actual leaf rectangles, including the hinge split.
/// If the original fits, use the normal resizable split hierarchy.
struct CompactPanes {
    struct Section: Identifiable {
        let id: Int
        let frame: CGRect
        let rows: PaneRows

        func offset(for target: CGRect?) -> CGFloat {
            guard let target else { return 0 }
            return min(max(0, rows.height - frame.height), max(0, target.midY - frame.height / 2))
        }
    }
    let sections: [Section]
    static let readable = CGSize(width: 125, height: 96)

    static func project(_ tree: Pane, in size: CGSize, division: DisplayDivision?, advance: CGFloat) -> [PaneRows.Item]
    {
        var leaves = [PaneRows.Item]()
        func project(_ pane: Pane, into box: CGRect, division: DisplayDivision? = nil) {
            switch pane {
            case .terminal(let id):
                leaves.append(.init(id: id, frame: box))
            case .split(let horizontal, let children, let weights):
                let layout = PaneFrames(
                    horizontal: horizontal, weights: weights, in: box.size,
                    division: division, advance: advance)
                for (child, frame) in zip(children, layout.frames) {
                    project(child, into: frame.offsetBy(dx: box.minX, dy: box.minY))
                }
            }
        }
        let bounds = CGRect(origin: .zero, size: size)
        project(tree, into: bounds, division: division)
        return leaves
    }

    /// Use the same geometry for the zoom transition as for the active
    /// split, including the visible portion of a scrolling section.
    static func preview(
        _ tree: Pane, in size: CGSize, division: DisplayDivision?, advance: CGFloat, focused: TerminalID
    ) -> [PaneRows.Item] {
        guard let compact = Self(tree, in: size, division: division, advance: advance) else {
            return project(tree, in: size, division: division, advance: advance)
        }
        return compact.sections.flatMap { section in
            let selected = section.rows.items.first { $0.id == focused }
            let offset = section.offset(for: selected?.frame)
            return section.rows.items.compactMap { item -> PaneRows.Item? in
                let frame = item.frame.offsetBy(dx: section.frame.minX, dy: section.frame.minY - offset)
                    .intersection(section.frame)
                return frame.isEmpty ? nil : PaneRows.Item(id: item.id, frame: frame)
            }
        }
    }

    init?(_ tree: Pane, in size: CGSize, division: DisplayDivision?, advance: CGFloat) {
        guard tree.ids.count > 2, size.width > 0, size.height > 0 else { return nil }
        let bounds = CGRect(origin: .zero, size: size)
        let leaves = Self.project(tree, in: size, division: division, advance: advance)
        guard leaves.contains(where: { $0.frame.width < Self.readable.width || $0.frame.height < Self.readable.height })
        else { return nil }
        if let division {
            sections = [true, false].map { first in
                let length = division.length(first: first)
                let start = division.start(first: first)
                let region =
                    division.horizontal
                    ? CGRect(x: start, y: 0, width: length, height: size.height)
                    : CGRect(x: 0, y: start, width: size.width, height: length)
                let ids = leaves.compactMap {
                    region.contains(CGPoint(x: $0.frame.midX, y: $0.frame.midY)) ? $0.id : nil
                }
                return Section(id: first ? 0 : 1, frame: region, rows: .init(ids, in: region.size))
            }
        } else {
            sections = [Section(id: 0, frame: bounds, rows: .init(leaves.map(\.id), in: size))]
        }
    }
}

struct CompactPaneGroup: View {
    let plan: CompactPanes
    let host: Computer

    private struct Section: View {
        let part: CompactPanes.Section
        let host: Computer
        @State private var position = ScrollPosition(edge: .top)

        private struct Target: Equatable {
            let id: TerminalID?
            let frame: CGRect?
            let viewport: CGSize
            let content: CGFloat
        }

        var body: some View {
            let item = part.rows.items.first { $0.id == host.selected }
            let target = Target(id: item?.id, frame: item?.frame, viewport: part.frame.size, content: part.rows.height)
            ScrollView {
                ZStack(alignment: .topLeading) {
                    ForEach(part.rows.items) { item in
                        if let terminal = host.terminals[item.id] {
                            PaneView(terminal: terminal, host: host, multiple: true)
                                .frame(width: item.frame.width, height: item.frame.height)
                                .offset(x: item.frame.minX, y: item.frame.minY)
                        }
                    }
                }
                .frame(width: part.frame.width, height: part.rows.height, alignment: .topLeading)
            }
            .scrollPosition($position)
            .scrollBounceBehavior(.basedOnSize)
            .onChange(of: target, initial: true) { _, target in
                // The pane is positioned with an offset in the split
                // canvas. Scroll to its actual bounds, not the unshifted
                // layout box reported by an ID-based scroll reader.
                guard let frame = target.frame else { return }
                position.scrollTo(y: part.offset(for: frame))
            }
        }
    }

    var body: some View {
        ZStack(alignment: .topLeading) {
            ForEach(plan.sections) { part in
                Section(part: part, host: host)
                    .frame(width: part.frame.width, height: part.frame.height)
                    .offset(x: part.frame.minX, y: part.frame.minY)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

/// Bound concurrent terminal attachments, without dropping a pane or
/// disabling split view on tabs that happen to exceed the working set.
extension Pane {
    var mobileGroups: [Pane] {
        let ordered = ids
        let limit = 12
        guard ordered.count > limit else { return [self] }
        let groups = (ordered.count + limit - 1) / limit
        return (0..<groups).compactMap { page in
            let range = (ordered.count * page / groups)..<(ordered.count * (page + 1) / groups)
            return keeping(Set(ordered[range]))
        }
    }

    private func keeping(_ wanted: Set<TerminalID>) -> Pane? {
        switch self {
        case .terminal(let id): return wanted.contains(id) ? self : nil
        case .split(let across, let children, let weights):
            var parts = [Pane]()
            var shares = [UInt64]()
            for (index, child) in children.enumerated() {
                if let part = child.keeping(wanted) {
                    parts.append(part)
                    shares.append(index < weights.count ? weights[index] : 1)
                }
            }
            if parts.count <= 1 { return parts.first }
            return .split(horizontal: across, children: parts, weights: shares)
        }
    }
}

extension Sidebar {
    func mobileGroup(containing id: TerminalID) -> Pane? {
        rows.first { $0.ids.contains(id) }?.mobileGroups.first { $0.ids.contains(id) }
    }
}
