import UIKit

/// A grid as the engine lent it, kept: its rows are drawn once they are needed,
/// when the program may have gone on.
@MainActor
final class GridInk {
    let text: [UInt8]
    let runs: [MSRun]
    /// The first run of each row, and the end of the last.
    let starts: [Int]
    let columns: Int
    let reverse: Bool
    let images: [(place: MSImage, image: UIImage)]
    let caret: (row: Int, column: Int, style: UInt8)?

    init(
        text: [UInt8], runs: [MSRun], starts: [Int], columns: Int, reverse: Bool,
        images: [(place: MSImage, image: UIImage)], caret: (row: Int, column: Int, style: UInt8)?
    ) {
        (self.text, self.runs, self.starts, self.columns) = (text, runs, starts, columns)
        (self.reverse, self.images, self.caret) = (reverse, images, caret)
    }
}

/// What a row is drawn with.
struct RowInk {
    let grid: GridInk
    let row: Int
}

typealias DrawnRow = ReelText<RowInk>.Row

/// The rows of the Terminals as pictures, each drawn once: a row that looks the
/// same is the same picture, wherever it stands. Drawing the text again for each
/// frame, or a whole screen of it for each answer, takes longer than a frame is
/// shown.
@MainActor
final class RowPictures {
    private struct Picture {
        let image: CGImage
        var used: Int
        var bytes: Int { image.bytesPerRow * image.height }
    }

    static let limit = 40 << 20
    private var pictures = [UInt64: Picture]()
    private var bytes = 0
    private var frame = 0
    private weak var painter: GridPainter?
    private var scale: CGFloat = 0
    private var ratio: CGFloat = 0
    private var idle: Task<Void, Never>?

    var count: Int { pictures.count }

    /// Before each frame that is shown from them.
    func begin(_ painter: GridPainter, scale: CGFloat, ratio: CGFloat) {
        if self.painter !== painter || self.scale != scale || self.ratio != ratio {
            drop()
            (self.painter, self.scale, self.ratio) = (painter, scale, ratio)
        }
        frame += 1
        guard bytes > Self.limit else { return }
        for (look, picture) in pictures.sorted(by: { $0.value.used < $1.value.used }) {
            guard bytes > Self.limit * 3 / 4, picture.used < frame - 1 else { return }
            pictures[look] = nil
            bytes -= picture.bytes
        }
    }

    /// The picture of a row; nil for one that nothing is in. `caret` draws the
    /// program's cursor, if it is there.
    func picture(_ row: DrawnRow, caret: Bool = false) -> CGImage? {
        let grid = row.ink.grid
        let caret = caret && grid.caret?.row == row.ink.row
        guard caret || row.row.look != 0 else { return nil }
        let look = caret ? row.row.look ^ 0x9E37_79B9 &* UInt64(1 + (grid.caret?.column ?? 0)) : row.row.look
        if pictures[look] != nil {
            pictures[look]?.used = frame
            return pictures[look]?.image
        }
        guard let image = painter?.picture(of: row.ink, caret: caret, scale: scale, ratio: ratio) else { return nil }
        let picture = Picture(image: image, used: frame)
        pictures[look] = picture
        bytes += picture.bytes
        return image
    }

    /// Whether it needs no drawing any more.
    func has(_ row: DrawnRow) -> Bool { row.row.look == 0 || pictures[row.row.look] != nil }

    /// Draws rows that will be needed, from one on, while there is time.
    func warm(from first: Int, by step: Int, count: Int, until deadline: CFTimeInterval, row: (Int) -> DrawnRow?) {
        for index in 0..<count {
            guard CACurrentMediaTime() < deadline else { return }
            guard let row = row(first + index * step) else { continue }
            if !has(row) { _ = picture(row) }
        }
    }

    /// They are kept for a while: the next drag begins with the rows of this one.
    func rest() {
        idle?.cancel()
        idle = Task { [weak self] in
            try? await Task.sleep(for: .seconds(20))
            guard !Task.isCancelled else { return }
            self?.drop()
        }
    }

    func wake() {
        idle?.cancel()
        idle = nil
    }

    func drop() {
        pictures.removeAll()
        bytes = 0
    }
}

/// Text that glides: the rows of a grid that stand, and between them a window on
/// a long strip of rows. A frame moves the strip, and gives pictures to the rows
/// that come into the window.
@MainActor
final class ReelSurface {
    /// The rows in one layer, by their numbers.
    @MainActor
    private final class Rows {
        let layer = CALayer()
        private var shown = [Int: (layer: CALayer, image: CGImage)]()
        private var spare = [CALayer]()

        init() { layer.anchorPoint = .zero }

        func set(_ row: Int, _ image: CGImage?, y: CGFloat, scale: CGFloat) {
            guard let image else {
                free(row)
                return
            }
            let old = shown[row]
            if let old, old.image === image { return }
            let cell = old?.layer ?? spare.popLast() ?? make()
            cell.contents = image
            cell.frame = CGRect(
                x: 0, y: y, width: CGFloat(image.width) / scale, height: CGFloat(image.height) / scale)
            if cell.isHidden { cell.isHidden = false }
            shown[row] = (cell, image)
        }

        private func make() -> CALayer {
            let cell = CALayer()
            cell.isOpaque = true
            cell.edgeAntialiasingMask = []
            cell.magnificationFilter = .nearest
            layer.addSublayer(cell)
            return cell
        }

        private func free(_ row: Int) {
            guard let old = shown.removeValue(forKey: row) else { return }
            old.layer.isHidden = true
            old.layer.contents = nil
            spare.append(old.layer)
        }

        func keep(only wanted: (Int) -> Bool) {
            for row in shown.keys where !wanted(row) { free(row) }
        }
    }

    private let base = CALayer()
    private let standing = Rows()
    private let window = CALayer()
    private let strip = Rows()
    /// The row of the text that the strip's own first one is. It is not far from
    /// what is shown: layers that are a long way from their parent lose precision.
    private var anchor = 0
    private var pitch: CGFloat = 0
    private var density: CGFloat = 0

    init() {
        for layer in [base, window] {
            layer.anchorPoint = .zero
            layer.masksToBounds = true
            layer.isOpaque = true
        }
        base.addSublayer(standing.layer)
        base.addSublayer(window)
        window.addSublayer(strip.layer)
    }

    var shows: Bool { base.superlayer != nil }

    private func batch(_ work: () -> Void) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        work()
        CATransaction.commit()
    }

    func clear() {
        guard shows else { return }
        batch {
            base.removeFromSuperlayer()
            standing.keep { _ in false }
            strip.keep { _ in false }
        }
    }

    /// Row `n` of the text is shown `shift` points under where row `n` of the
    /// grid stands, within the rows of `band`. The others show the grid.
    func show(
        on view: UIView, area: CGRect, scale: CGFloat, row height: CGFloat, background: CGColor,
        rows: Int, band: Range<Int>, shift: CGFloat, grid: (Int) -> CGImage?, text: (Int) -> CGImage?
    ) {
        guard height > 0, scale > 0, shift.isFinite else { return }
        func pixel(_ value: CGFloat) -> CGFloat { (value * scale).rounded() / scale }
        batch {
            if base.superlayer !== view.layer { view.layer.addSublayer(base) }
            if base.frame != area { base.frame = area }
            if base.backgroundColor != background {
                base.backgroundColor = background
                window.backgroundColor = background
            }
            if pitch != height || density != scale {
                standing.keep { _ in false }
                strip.keep { _ in false }
                (pitch, density) = (height, scale)
            }
            standing.keep { $0 < rows && !band.contains($0) }
            for row in 0..<rows where !band.contains(row) {
                standing.set(row, grid(row), y: pixel(CGFloat(row) * height), scale: scale)
            }
            window.isHidden = band.isEmpty
            guard !band.isEmpty else {
                strip.keep { _ in false }
                return
            }
            let top = pixel(CGFloat(band.lowerBound) * height)
            let bottom = pixel(CGFloat(band.upperBound) * height)
            let frame = CGRect(x: 0, y: top, width: area.width, height: bottom - top)
            if window.frame != frame { window.frame = frame }
            let down = pixel(shift)
            let first = Int(((top - down) / height + 0.001).rounded(.down))
            let last = Int(((bottom - down) / height - 0.001).rounded(.up)) - 1
            guard first <= last, last - first <= band.count + 2 else { return }
            if abs(first - anchor) > 400 {
                strip.keep { _ in false }
                anchor = first
            }
            strip.layer.position = CGPoint(x: 0, y: down - top + pixel(CGFloat(anchor) * height))
            strip.keep { first <= $0 && $0 <= last }
            for row in first...last {
                strip.set(row, text(row), y: pixel(CGFloat(row - anchor) * height), scale: scale)
            }
        }
    }
}

extension ProgramScroll {
    /// Shows the text where it is now. What time of the frame is left gives
    /// pictures to the rows that come next.
    func show(
        on view: UIView, surface: ReelSurface, pictures: RowPictures, scale: CGFloat, caret: Bool,
        until deadline: CFTimeInterval
    ) {
        let (text, band) = (text, text.band ?? 0..<0)
        pictures.begin(painter, scale: scale, ratio: height / painter.cell.height)
        if shows {
            let face = text.face(at: place)
            surface.show(
                on: view, area: area, scale: scale, row: height,
                background: painter.ground(reversed: text.grid.first?.ink.grid.reverse == true),
                rows: face.grid.count, band: face.band, shift: place * height,
                grid: { pictures.picture(face.grid[$0], caret: caret) },
                text: { text[$0].flatMap { pictures.picture($0) } })
        } else {
            pictures.warm(from: 0, by: 1, count: text.grid.count, until: deadline) { text.grid[$0] }
        }
        guard !band.isEmpty else { return }
        let top = Int((CGFloat(band.lowerBound) - place).rounded(.down))
        for step in way < 0 ? [-1, 1] : [1, -1] {
            pictures.warm(from: step < 0 ? top : top + band.count, by: step, count: band.count, until: deadline) {
                text[$0]
            }
        }
    }
}
