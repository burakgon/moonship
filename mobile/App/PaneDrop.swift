import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

/// A local drag cannot refer to a terminal on a different connection,
/// even if the server reuses a numeric ID before a slow drop completes.
struct PaneReference: Codable, Equatable, Transferable {
    let connection: UUID
    let terminal: TerminalID

    @MainActor init(_ id: TerminalID, on host: Computer) {
        connection = host.connectionID
        terminal = id
    }

    @MainActor func belongs(to host: Computer) -> Bool {
        host.canInteract && host.connectionID == connection && host.terminals[terminal] != nil
    }

    static var transferRepresentation: some TransferRepresentation {
        CodableRepresentation(contentType: UTType(exportedAs: "com.bgnresearch.moonship.pane", conformingTo: .data))
            .visibility(.ownProcess)
    }
}

extension View {
    func draggablePane(_ id: TerminalID, on host: Computer) -> some View {
        let facts = host.facts[id] ?? Facts(id: id)
        return draggable(PaneReference(id, on: host)) {
            Label(facts.displayName, systemImage: facts.glyph)
                .lineLimit(1)
                .font(.subheadline.weight(.semibold))
                .padding(.horizontal, 14).frame(minHeight: 44)
                .background(.regularMaterial, in: .rect(cornerRadius: 16))
        }
        .dragConfiguration(
            .init(operationsWithinApp: .init(allowMove: true), operationsOutsideApp: .init(allowCopy: false)))
    }
}

/// Pick the closest edge in normalized coordinates. The center drops on
/// the right, which matches dropping one Sidebar row on another.
extension Side {
    static func nearest(to point: CGPoint, in size: CGSize) -> Side? {
        guard size.width > 0, size.height > 0, point.x.isFinite, point.y.isFinite,
            size.width.isFinite, size.height.isFinite
        else { return nil }
        let x = min(1, max(0, point.x / size.width))
        let y = min(1, max(0, point.y / size.height))
        if min(x, 1 - x) <= min(y, 1 - y) { return x < 0.5 ? .left : .right }
        return y < 0.5 ? .up : .down
    }

    func preview(in size: CGSize) -> CGRect {
        let rect = CGRect(origin: .zero, size: size)
        switch self {
        case .left: return rect.divided(atDistance: size.width / 2, from: .minXEdge).slice
        case .right: return rect.divided(atDistance: size.width / 2, from: .maxXEdge).slice
        case .up: return rect.divided(atDistance: size.height / 2, from: .minYEdge).slice
        case .down: return rect.divided(atDistance: size.height / 2, from: .maxYEdge).slice
        }
    }
}

private enum PaneDrop: Transferable {
    case terminal(PaneReference)
    case document(TransferredDocument)

    static var transferRepresentation: some TransferRepresentation {
        ProxyRepresentation(importing: { (item: PaneReference) in PaneDrop.terminal(item) })
        ProxyRepresentation(importing: { (item: TransferredDocument) in PaneDrop.document(item) })
    }
}

struct PaneDestination: ViewModifier {
    let terminal: Terminal
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var hint: Hint?
    // DropSession.location is pane-local. On iPhone Duo, size can be
    // that of the containing scene even for a nested split.
    @State private var paneSize = CGSize.zero
    private enum Hint: Equatable {
        case divide(Side)
        case upload
    }

    func body(content: Content) -> some View {
        content
            .overlay { if let hint { highlight(hint).allowsHitTesting(false).accessibilityHidden(true) } }
            .onGeometryChange(for: CGSize.self) {
                $0.size
            } action: {
                paneSize = $0
            }
            .dropDestination(for: PaneDrop.self, isEnabled: host.canInteract && !fleet.locked) { values, session in
                hint = nil
                guard !fleet.locked, fleet.panel == nil, fleet.current === host, host.canInteract,
                    host.terminals[terminal.id] === terminal
                else { return }
                guard session.itemsCount == 1, values.count == 1, let item = values.first else {
                    host.notice = String(localized: "Drop one item at a time.")
                    return
                }
                switch item {
                case .terminal(let source):
                    guard session.localSession != nil, source.belongs(to: host), source.terminal != terminal.id,
                        let side = Side.nearest(to: session.location, in: paneSize)
                    else { return }
                    host.perform(.join(source.terminal, terminal.id, side))
                case .document(.error(let reason)):
                    host.notice = reason
                case .document(.file(let item)):
                    if host.selected != terminal.id { fleet.select(host, terminal.id) }
                    fleet.panel = .droppedFile(host.id, terminal.id, item)
                }
            }
            .dropConfiguration { session in
                let moving = session.localSession != nil && session.suggestedOperations.contains(.move)
                return .init(operation: moving ? .move : .copy)
            }
            .onDropSessionUpdated { session in
                switch session.phase {
                case .entering, .active:
                    if session.localSession == nil {
                        hint = .upload
                    } else {
                        hint = Side.nearest(to: session.location, in: paneSize).map(Hint.divide)
                    }
                default: hint = nil
                }
            }
    }

    private func highlight(_ hint: Hint) -> some View {
        GeometryReader { geometry in
            let side: Side? = if case .divide(let side) = hint { side } else { nil }
            let rect = side?.preview(in: geometry.size) ?? CGRect(origin: .zero, size: geometry.size)
            ZStack {
                RoundedRectangle(cornerRadius: 14).fill(theme.tint.opacity(0.17))
                    .overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(theme.tint, lineWidth: 2) }
                if rect.width > 60, rect.height > 50 {
                    Image(systemName: side?.symbol ?? "square.and.arrow.up")
                        .font(.title2.weight(.semibold)).padding(12).foregroundStyle(theme.tint)
                        .background(theme.sheet, in: .circle)
                }
            }
            .padding(4)
            .frame(width: rect.width, height: rect.height)
            .position(x: rect.midX, y: rect.midY)
        }
    }
}
