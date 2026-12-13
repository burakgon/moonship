import CoreText
import ImageIO
import MoonshipBridge
import UIKit

/// The desktop can temporarily own the row/column count. Rendering, selecting
/// and SGR pixel reporting must invert the same fit, including fractional cells.
struct GridProjection {
    let bounds: CGRect
    let cell: CGSize
    let columns, rows: UInt16
    let ratio: CGFloat

    init(_ bounds: CGRect, cell: CGSize, columns: UInt16, rows: UInt16) {
        self.bounds = bounds
        self.cell = cell
        self.columns = max(1, columns)
        self.rows = max(1, rows)
        ratio = min(
            1, max(0, bounds.width) / max(1, CGFloat(self.columns) * cell.width),
            max(0, bounds.height) / max(1, CGFloat(self.rows) * cell.height))
    }

    struct Hit {
        let cell: CellPoint
        let x, y: UInt32
    }

    func hit(_ point: CGPoint, scale: CGFloat) -> Hit? {
        guard ratio > 0, cell.width > 0, cell.height > 0, point.x.isFinite, point.y.isFinite else { return nil }
        let col = max(0, (point.x - bounds.minX) / (ratio * cell.width))
        let row = max(0, (point.y - bounds.minY) / (ratio * cell.height))
        let position = CellPoint(row: UInt16(min(row, CGFloat(rows - 1))), col: UInt16(min(col, CGFloat(columns - 1))))
        let width = max(1, (cell.width * max(1, scale)).rounded())
        let height = max(1, (cell.height * max(1, scale)).rounded())
        return Hit(
            cell: position,
            x: UInt32(min(CGFloat(columns) * width - 1, col * width, CGFloat(UInt32.max - 1))),
            y: UInt32(min(CGFloat(rows) * height - 1, row * height, CGFloat(UInt32.max - 1))))
    }
}

@MainActor
final class GridPainter {
    let theme: Theme
    let type: TypeSettings
    let cell: CGSize
    private let fonts: [UIFont]
    private let baseline: CGFloat
    private let sprites: CellSprites
    private let colors: [UIColor]
    private let background, foreground: UIColor
    private var cache = [UInt32: UIColor]()
    private let imageCache = NSCache<NSNumber, UIImage>()
    private struct Line: Hashable {
        let text: String
        let font: Int
    }
    private var lines = [Line: CTLine]()
    private var lastLines = [Line: CTLine]()
    private var lineBytes = 0
    private weak var previous: Screen?

    init(theme: Theme, type: TypeSettings, scale: CGFloat) {
        self.theme = theme
        self.type = type
        imageCache.totalCostLimit = 24 << 20
        imageCache.countLimit = 24
        let regular = type.font()
        fonts = [regular, type.font(bold: true), type.font(italic: true), type.font(bold: true, italic: true)]
        let advance = ("M" as NSString).size(withAttributes: [.font: regular]).width
        let height = ceil(regular.lineHeight * type.leading * scale) / scale
        cell = CGSize(width: max(1, advance), height: max(1, height))
        sprites = CellSprites(cell: cell, font: regular, scale: scale)
        baseline = round(((height - regular.lineHeight) / 2 + regular.ascender) * scale) / scale
        colors = (0..<256).map { UIColor(rgb: theme.indexed($0)) }
        foreground = UIColor(rgb: theme.foreground)
        background = UIColor(rgb: theme.background)
    }

    func fit(_ bounds: CGRect, scale: CGFloat) -> GridSize {
        .init(
            columns: UInt16(max(2, min(1024, floor(bounds.width / cell.width)))),
            rows: UInt16(max(1, min(512, floor(bounds.height / cell.height)))),
            cellWidth: UInt16(max(1, (cell.width * scale).rounded())),
            cellHeight: UInt16(max(1, (cell.height * scale).rounded())),
            colors: [theme.foreground, theme.background, theme.cursor])
    }

    private func color(_ code: UInt32, fallback: UIColor, bright: Bool = false) -> UIColor {
        if code == 0 { return fallback }
        if code >> 24 == 1 {
            let index = Int(code & 255)
            return colors[bright && index < 8 ? index + 8 : index]
        }
        if let c = cache[code] { return c }
        let c = UIColor(rgb: code)
        if cache.count >= 512 { cache.removeAll(keepingCapacity: true) }
        cache[code] = c
        return c
    }

    private static func lightness(_ c: UIColor) -> CGFloat {
        var r: CGFloat = 0
        var g: CGFloat = 0
        var b: CGFloat = 0
        var alpha: CGFloat = 0
        c.getRed(&r, green: &g, blue: &b, alpha: &alpha)
        return 0.299 * r + 0.587 * g + 0.114 * b
    }

    private func ink(_ run: MSRun, reverse: Bool) -> (UIColor, UIColor) {
        let flags = run.attrs
        var fg = color(run.fg, fallback: foreground, bright: type.bright && flags & 1 != 0)
        var bg = color(run.bg, fallback: background)
        if (flags & 16 != 0) != reverse { swap(&fg, &bg) }
        if type.improveContrast && run.fg != run.bg {
            let lightness = Self.lightness(bg)
            if abs(Self.lightness(fg) - lightness) < 0.25 { fg = lightness < 0.5 ? .white : .black }
        }
        if flags & 2 != 0 { fg = fg.withAlphaComponent(0.62) }
        return (fg, bg)
    }

    /// The same strings recur on every frame of many terminal applications.
    /// Bind color when drawing so palette animations can reuse shaped glyphs.
    private func layout(_ value: String, font: Int) -> CTLine {
        let key = Line(text: value, font: font)
        if let cached = lines[key] { return cached }
        let line: CTLine
        if let cached = lastLines[key] {
            line = cached
        } else {
            let ink = NSAttributedString(
                string: value,
                attributes: [
                    .font: fonts[font], .ligature: 0, .kern: 0,
                    NSAttributedString.Key(kCTForegroundColorFromContextAttributeName as String): true,
                ])
            line = CTLineCreateWithAttributedString(ink)
        }
        let size = value.utf8.count
        if size <= 1024 {
            if lines.count >= 768 || lineBytes + size > 32768 {
                lastLines = lines
                lines = [:]
                lineBytes = 0
            }
            lines[key] = line
            lineBytes += size
        }
        return line
    }

    func draw(
        _ screen: Screen, in rect: CGRect, using context: CGContext, selection: (CellPoint, CellPoint)?,
        match: Match?, cursor: Bool, scale: CGFloat
    ) -> CGRect {
        // ms_frame lends spans until the next call on this screen. Do not
        // query the engine, reenter a view or await from inside this scope.
        let frame = screen.frame
        let base = frame.reverse == 0 ? background : foreground
        context.setFillColor(base.cgColor)
        context.fill(rect)
        context.saveGState()
        defer { context.restoreGState() }
        context.clip(to: rect)
        context.translateBy(x: rect.minX, y: rect.minY)
        // A desktop viewer may have borrowed the grid. Fit its entire image
        // until the next interaction actually requests this view's size.
        let ratio = GridProjection(rect, cell: cell, columns: frame.columns, rows: frame.rows).ratio
        context.scaleBy(x: ratio, y: ratio)
        context.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        context.setShouldAntialias(true)
        context.setShouldSmoothFonts(true)
        if previous !== screen {
            imageCache.removeAllObjects()
            previous = screen
        }
        let pictures = UnsafeBufferPointer(start: frame.images, count: frame.imageCount)
        let runs = UnsafeBufferPointer(start: frame.runs, count: frame.runCount)
        let text = UnsafeBufferPointer(start: frame.text.data, count: frame.text.count)
        for image in pictures where image.z < 0 { drawImage(image, scale: scale) }
        for run in runs {
            let r = CGRect(
                x: CGFloat(run.col) * cell.width, y: CGFloat(run.row) * cell.height,
                width: CGFloat(run.columns) * cell.width, height: cell.height)
            let (fg, bg) = ink(run, reverse: frame.reverse != 0)
            if bg !== base {
                context.setFillColor(bg.cgColor)
                context.fill(r)
            }
            guard run.attrs & 32 == 0 else { continue }
            let start = Int(run.offset)
            let string = String(decoding: text[start..<(start + Int(run.length))], as: UTF8.self)
            if run.length == 3, run.columns == 1, let code = string.unicodeScalars.first?.value,
                let mask = sprites.mask(code)
            {
                context.setFillColor(fg.cgColor)
                sprites.draw(mask, in: r, using: context)
            } else if !string.isEmpty && string != " " {
                let line = layout(string, font: Int(run.attrs & 1) + Int((run.attrs & 4) >> 1))
                context.setFillColor(fg.cgColor)
                context.textPosition = CGPoint(x: r.minX, y: r.minY + baseline)
                CTLineDraw(line, context)
            }
            if run.underline != 0 {
                context.setFillColor(color(run.underlineColor, fallback: fg).cgColor)
                context.fill(CGRect(x: r.minX, y: r.maxY - 2, width: r.width, height: 1))
                if run.underline == 2 { context.fill(CGRect(x: r.minX, y: r.maxY - 4, width: r.width, height: 1)) }
            }
            if run.attrs & 64 != 0 || run.attrs & 128 != 0 {
                context.setFillColor(fg.cgColor)
                if run.attrs & 64 != 0 { context.fill(CGRect(x: r.minX, y: r.midY, width: r.width, height: 1)) }
                if run.attrs & 128 != 0 { context.fill(CGRect(x: r.minX, y: r.minY, width: r.width, height: 1)) }
            }
        }
        for image in pictures where image.z >= 0 { drawImage(image, scale: scale) }
        if let match {
            highlight(context, frame, match.first, match.last, color: UIColor.systemOrange.withAlphaComponent(0.47))
        }
        if let (a, b) = selection {
            let position: (CellPoint) -> Position = { Position(frame.first &+ UInt64($0.row), UInt32($0.col)) }
            highlight(
                context, frame, position(min(a, b)), position(max(a, b)),
                color: UIColor(rgb: theme.cursor).withAlphaComponent(0.36))
        }
        var caret = CGRect(
            x: CGFloat(frame.column) * cell.width, y: CGFloat(frame.row) * cell.height,
            width: cell.width, height: cell.height)
        if cursor && frame.cursor != 0 {
            let style = frame.cursor == 1 ? type.cursor : Int(frame.cursor) - 2
            var alpha: CGFloat = 1
            switch style {
            case 0: alpha = 0.55
            case 1:
                caret.origin.y = caret.maxY - 2
                caret.size.height = 2
            default: caret.size.width = 2
            }
            context.setFillColor(UIColor(rgb: theme.cursor).withAlphaComponent(alpha).cgColor)
            context.fill(caret)
        }
        return caret.applying(.init(scaleX: ratio, y: ratio)).offsetBy(dx: rect.minX, dy: rect.minY)
    }

    private func highlight(_ context: CGContext, _ f: MSFrame, _ start: Position, _ end: Position, color: UIColor) {
        context.setFillColor(color.cgColor)
        for row in 0..<f.rows {
            let n = f.first &+ UInt64(row)
            guard n >= start.row && n <= end.row else { continue }
            let first = n == start.row ? min(Int(start.col), Int(f.columns)) : 0
            let last = n == end.row ? min(Int(end.col) + 1, Int(f.columns)) : Int(f.columns)
            context.fill(
                CGRect(
                    x: CGFloat(first) * cell.width, y: CGFloat(row) * cell.height,
                    width: CGFloat(max(last - first, 0)) * cell.width, height: cell.height))
        }
    }

    private func drawImage(_ p: MSImage, scale: CGFloat) {
        let image: UIImage
        if let cached = imageCache.object(forKey: NSNumber(value: p.serial)) {
            image = cached
        } else {
            guard p.width > 0, p.height > 0, UInt64(p.width) * UInt64(p.height) <= 16 << 20 else { return }
            let cg: CGImage?
            if p.format == 2 {
                let data = p.bytes.bytes
                guard let source = CGImageSourceCreateWithData(data as CFData, nil),
                    let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
                    info[kCGImagePropertyPixelWidth] as? Int == Int(p.width),
                    info[kCGImagePropertyPixelHeight] as? Int == Int(p.height)
                else { return }
                cg = CGImageSourceCreateImageAtIndex(source, 0, nil)
            } else {
                let componentCount = p.format == 0 ? 3 : 4
                guard p.bytes.count == componentCount * Int(p.width) * Int(p.height),
                    let source = CGDataProvider(data: p.bytes.bytes as CFData)
                else { return }
                let alpha: CGImageAlphaInfo = p.format == 0 ? .none : .last
                cg = CGImage(
                    width: Int(p.width), height: Int(p.height), bitsPerComponent: 8,
                    bitsPerPixel: componentCount * 8, bytesPerRow: componentCount * Int(p.width),
                    space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGBitmapInfo(rawValue: alpha.rawValue),
                    provider: source, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
            }
            guard let cg else { return }
            image = UIImage(cgImage: cg)
            imageCache.setObject(
                image, forKey: NSNumber(value: p.serial), cost: cg.width * cg.height * max(4, cg.bitsPerPixel / 8))
        }
        let source = CGRect(x: CGFloat(p.x), y: CGFloat(p.y), width: CGFloat(p.w), height: CGFloat(p.h))
        let cropped = image.cgImage?.cropping(to: source).map { UIImage(cgImage: $0) } ?? image
        let width = p.fitX > 0 ? CGFloat(p.fitX) * cell.width : cropped.size.width / scale
        let height = p.fitY > 0 ? CGFloat(p.fitY) * cell.height : cropped.size.height / scale
        let w = p.fitX == 0 && p.fitY != 0 ? height * cropped.size.width / cropped.size.height : width
        let h = p.fitY == 0 && p.fitX != 0 ? width * cropped.size.height / cropped.size.width : height
        cropped.draw(
            in: CGRect(
                x: CGFloat(p.col) * cell.width + CGFloat(p.offsetX) / scale,
                y: CGFloat(p.row) * cell.height + CGFloat(p.offsetY) / scale,
                width: w, height: h))
    }
}
