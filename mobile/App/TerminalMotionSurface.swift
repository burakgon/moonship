import MoonshipBridge
import SwiftUI

/// This surface owns no terminal session. Each pane has its own clipped
/// live grid, header and outline. Only the layer geometry changes with
/// the fingers. Output from the terminal invalidates just its own grid.
struct TerminalMotionSurface: UIViewRepresentable {
    let zoom: TerminalZoom
    let paths: [PanelPath]
    let viewport: CGRect
    let theme: Theme
    let type: TypeSettings
    let previews: [TerminalID: Screen]

    func makeUIView(context: Context) -> Stage { Stage() }
    func updateUIView(_ view: Stage, context: Context) {
        view.install(self)
    }
    static func dismantleUIView(_ view: Stage, coordinator: ()) { view.removePanels() }

    final class Stage: UIView {
        weak var owner: TerminalZoom?
        private var panels = [Panel]()
        private var origin = CGPoint.zero
        private var session: UUID?

        func install(_ model: TerminalMotionSurface) {
            if session != model.zoom.session {
                removePanels()
                isUserInteractionEnabled = false
                accessibilityElementsHidden = true
                clipsToBounds = true
                owner = model.zoom
                owner?.stage = self
                session = model.zoom.session
                let area = model.viewport.width * model.viewport.height
                let budget = max(42000, min(1.3 * area, 2.1 * area / CGFloat(max(1, model.paths.count))))
                let scale = max(1, traitCollection.displayScale)
                let painter = GridPainter(theme: model.theme, type: model.type, scale: scale)
                for path in model.paths {
                    let panel = Panel(path, painter: painter, budget: budget)
                    panels.append(panel)
                    addSubview(panel)
                }
            }
            for panel in panels { panel.accept(model.previews[panel.path.id]) }
            origin = model.viewport.origin
            drawPose(model.zoom.pose)
        }

        func drawPose(_ pose: PinchPose) {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            for panel in panels { panel.place(pose, origin: origin) }
            CATransaction.commit()
        }

        func removePanels() {
            if owner?.stage === self { owner?.stage = nil }
            owner = nil
            for panel in panels {
                panel.detach()
                panel.removeFromSuperview()
            }
            panels.removeAll()
            session = nil
        }
    }

    private final class Panel: UIView {
        let path: PanelPath
        let painter: GridPainter
        let budget: CGFloat
        private let header = UIView()
        private let icon = UIImageView()
        private let name = UILabel()
        private let options = UIImageView()
        private let expand = UIImageView()
        private let close = UIImageView()
        private let maskViewForGrid = UIView()
        private let grid: Grid
        private let highlight: UIColor
        private var a: TerminalCrop?
        private var b: TerminalCrop?
        private var raster: CGFloat = 1
        private var pose = PinchPose.rest
        private var lastOrigin = CGPoint.zero

        init(_ path: PanelPath, painter: GridPainter, budget: CGFloat) {
            self.path = path
            self.painter = painter
            self.budget = budget
            self.grid = Grid(path, painter: painter)
            self.highlight = UIColor(rgb: painter.theme.actionRGB)
            super.init(frame: .zero)
            backgroundColor = UIColor(rgb: painter.theme.background)
            clipsToBounds = true
            layer.cornerCurve = .continuous
            maskViewForGrid.clipsToBounds = true
            addSubview(maskViewForGrid)
            maskViewForGrid.addSubview(grid)
            addSubview(header)
            let muted = UIColor(rgb: painter.theme.mutedRGB)
            header.clipsToBounds = true
            header.backgroundColor = (path.selected ? highlight : muted).withAlphaComponent(path.selected ? 0.17 : 0.07)
            name.text = path.terminal.facts.displayName
            name.font = .systemFont(ofSize: 15, weight: .semibold)
            name.textColor = path.selected ? highlight : UIColor(rgb: painter.theme.foreground)
            name.lineBreakMode = .byTruncatingMiddle
            name.minimumScaleFactor = 0.62
            name.adjustsFontSizeToFitWidth = true
            let small = UIImage.SymbolConfiguration(pointSize: 12, weight: .semibold)
            let shelfIcon = path.selected && (path.start.shelf || path.end.shelf)
            icon.image = UIImage(
                systemName: shelfIcon ? "checkmark.circle.fill" : path.terminal.facts.glyph, withConfiguration: small)
            expand.image = UIImage(systemName: "arrow.up.left.and.arrow.down.right", withConfiguration: small)
            icon.tintColor = path.selected ? highlight : muted
            options.image = UIImage(systemName: "ellipsis", withConfiguration: small)
            options.tintColor = icon.tintColor
            expand.tintColor = icon.tintColor
            close.image = UIImage(systemName: "xmark", withConfiguration: small)
            close.tintColor = muted
            close.backgroundColor = muted.withAlphaComponent(0.1)
            close.layer.cornerRadius = 12.5
            for view in [icon, expand, options, close] { view.contentMode = .center }
            for view in [name, icon, expand, options, close] { header.addSubview(view) }
            configureImage()
            path.terminal.observe(self) { [weak self] in
                guard let self, self.path.snapshot == nil else { return }
                self.configureImage()
                self.place(self.pose, origin: self.lastOrigin)
            }
        }

        required init?(coder: NSCoder) { nil }
        func detach() { path.terminal.observe(self, nil) }

        func accept(_ preview: Screen?) {
            guard let preview, !path.terminal.ready, grid.preview !== preview else { return }
            grid.preview = preview
            configureImage()
        }

        private func configureImage() {
            guard let screen = grid.preview ?? path.snapshot ?? path.terminal.visible else { return }
            let row = screen.frame.row
            func crop(_ endpoint: PanelPath.Endpoint) -> TerminalCrop {
                TerminalCrop(
                    endpoint.canvas, cell: painter.cell, pointSize: painter.type.size, columns: screen.columns,
                    rows: screen.rows, row: row, shelf: endpoint.shelf)
            }
            let start = crop(path.start)
            let end = crop(path.end)
            a = start
            b = end
            let w = max(1, CGFloat(screen.columns) * painter.cell.width)
            let h = max(1, CGFloat(screen.rows) * painter.cell.height)
            raster = min(max(start.scale, end.scale), sqrt(budget / (w * h)), 2048 / max(w, h))
            guard raster > 0 else { return }
            grid.bounds = CGRect(x: 0, y: 0, width: w * raster, height: h * raster)
            grid.setNeedsDisplay()
        }

        func place(_ value: PinchPose, origin: CGPoint) {
            pose = value
            lastOrigin = origin
            let p = value.progress
            let start = path.start
            let end = path.end
            let box = PinchGeometry.frame(start.outer, end.outer, value)
            let canvas = PinchGeometry.frame(start.canvas, end.canvas, value)
            let shelf = start.shelf ? 1 - p : end.shelf ? p : 0
            let heading = start.heading + (end.heading - start.heading) * p
            frame = box.offsetBy(dx: -origin.x, dy: -origin.y)
            layer.cornerRadius = start.radius + (end.radius - start.radius) * p
            let edge = path.selected ? (1 - shelf) * min(1, heading / 44) : 0
            layer.borderColor = highlight.withAlphaComponent(0.65).cgColor
            layer.borderWidth = 1.3 * edge
            header.frame = CGRect(x: 0, y: heading - 44, width: box.width, height: 44)
            header.alpha = min(1, heading / 44)
            header.backgroundColor = (path.selected ? highlight : UIColor(rgb: painter.theme.mutedRGB))
                .withAlphaComponent(shelf * (path.selected ? 0.17 : 0.07))
            let hasIcon = min(1, max(0, (box.width - 165) / 9))
            let leading = 4 + 6 * min(1, max(0, (box.width - 105) / 10)) + 19 * hasIcon
            icon.alpha = hasIcon
            icon.frame = CGRect(x: 9, y: 0, width: 15, height: 44)
            let canClose = path.terminal.host?.online == true ? min(1, max(0, (box.width - 114) / 8)) : 0
            let trailing = (1 - shelf) * 88 + shelf * (4 + 38 * canClose)
            name.frame = CGRect(x: leading, y: 0, width: max(0, box.width - leading - trailing), height: 44)
            expand.frame = CGRect(x: box.width - 88, y: 0, width: 44, height: 44)
            expand.alpha = 1 - shelf
            options.frame = CGRect(x: box.width - 44, y: 0, width: 44, height: 44)
            options.alpha = 1 - shelf
            close.alpha = shelf * canClose
            close.frame = CGRect(x: box.width - 34.5, y: 9.5, width: 25, height: 25)
            maskViewForGrid.frame = canvas.offsetBy(dx: -box.minX, dy: -box.minY)
            if let a, let b, raster > 0 {
                let scale = (a.scale + (b.scale - a.scale) * p) / raster
                grid.transform = CGAffineTransform(scaleX: scale, y: scale)
                grid.layer.position = CGPoint(x: 0, y: -(a.shift + (b.shift - a.shift) * p))
            }
        }
    }

    private final class Grid: UIView {
        let path: PanelPath
        let painter: GridPainter
        var preview: Screen?
        init(_ path: PanelPath, painter: GridPainter) {
            self.path = path
            self.painter = painter
            super.init(frame: .zero)
            layer.anchorPoint = .zero
            isOpaque = true
            backgroundColor = UIColor(rgb: painter.theme.background)
        }
        required init?(coder: NSCoder) { nil }

        override func draw(_ rect: CGRect) {
            let terminal = path.terminal
            guard let image = preview ?? path.snapshot ?? terminal.visible,
                let context = UIGraphicsGetCurrentContext(), !bounds.isEmpty
            else { return }
            _ = painter.draw(
                image, in: bounds, using: context, selection: terminal.selection,
                match: terminal.match, cursor: path.selected && !terminal.showingHistory,
                scale: max(1, traitCollection.displayScale))
        }
    }
}
