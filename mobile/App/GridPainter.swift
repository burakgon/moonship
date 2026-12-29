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

    func ground(reversed: Bool) -> CGColor { (reversed ? foreground : background).cgColor }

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
        _ screen: Screen, in rect: CGRect, using context: CGContext, match: Match?, cursor: Bool, scale: CGFloat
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
        keepImages(of: screen)
        let pictures = UnsafeBufferPointer(start: frame.images, count: frame.imageCount)
        let runs = UnsafeBufferPointer(start: frame.runs, count: frame.runCount)
        let text = UnsafeBufferPointer(start: frame.text.data, count: frame.text.count)
        for image in pictures where image.z < 0 { drawImage(image, scale: scale) }
        draw(runs, text: text, reverse: frame.reverse != 0, using: context)
        for image in pictures where image.z >= 0 { drawImage(image, scale: scale) }
        if let match {
            highlight(context, frame, match.first, match.last, color: UIColor.systemOrange.withAlphaComponent(0.47))
        }
        let caret = CGRect(
            x: CGFloat(frame.column) * cell.width, y: CGFloat(frame.row) * cell.height,
            width: cell.width, height: cell.height)
        if cursor && frame.cursor != 0 { drawCaret(in: caret, style: frame.cursor, using: context) }
        return caret.applying(.init(scaleX: ratio, y: ratio)).offsetBy(dx: rect.minX, dy: rect.minY)
    }

    private func drawCaret(in cell: CGRect, style: UInt8, using context: CGContext) {
        var caret = cell
        var alpha: CGFloat = 1
        switch style == 1 ? type.cursor : Int(style) - 2 {
        case 0: alpha = 0.55
        case 1:
            caret.origin.y = caret.maxY - 2
            caret.size.height = 2
        default: caret.size.width = 2
        }
        context.setFillColor(UIColor(rgb: theme.cursor).withAlphaComponent(alpha).cgColor)
        context.fill(caret)
    }

    private func draw(
        _ runs: UnsafeBufferPointer<MSRun>, text: UnsafeBufferPointer<UInt8>, reverse: Bool, using context: CGContext
    ) {
        let base = reverse ? foreground : background
        for run in runs {
            let r = CGRect(
                x: CGFloat(run.col) * cell.width, y: CGFloat(run.row) * cell.height,
                width: CGFloat(run.columns) * cell.width, height: cell.height)
            let (fg, bg) = ink(run, reverse: reverse)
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
                let font = Int(run.attrs & 1) + Int((run.attrs & 4) >> 1)
                context.setFillColor(fg.cgColor)
                if run.columns == 1, let sign = Self.asText(string) {
                    draw(sign: layout(sign, font: font), in: r, using: context)
                } else {
                    context.textPosition = CGPoint(x: r.minX, y: r.minY + baseline)
                    CTLineDraw(layout(string, font: font), context)
                }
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
    }

    /// A sign that is text as long as nothing says otherwise, and could be an emoji: with the
    /// character that asks for its text. The first font that iOS finds for “⏺” is the one of the
    /// emoji, which are in color and two cells wide.
    static func asText(_ string: String) -> String? {
        let signs = string.unicodeScalars
        guard let sign = signs.first, signs.count == 1, sign.value > 0x7F, sign.properties.isEmoji,
            !sign.properties.isEmojiPresentation
        else { return nil }
        return string + "\u{FE0E}"
    }

    /// The font that has it need not be of the cells' width: a wider one is made smaller, about
    /// the middle of a letter.
    private func draw(sign line: CTLine, in cell: CGRect, using context: CGContext) {
        let width = CTLineGetTypographicBounds(line, nil, nil, nil)
        let scale = width > cell.width * 1.1 ? cell.width / width : 1
        let up = CTFontGetXHeight(fonts[0] as CTFont) / 2 * (1 - scale)
        context.saveGState()
        context.translateBy(x: cell.minX, y: cell.minY + baseline - up)
        context.scaleBy(x: scale, y: scale)
        context.textPosition = .zero
        CTLineDraw(line, context)
        context.restoreGState()
    }

    // MARK: Rows by themselves

    private static func mix(_ hash: inout UInt64, _ value: UInt64) {
        hash = (hash ^ value) &* 0x9E37_79B9_7F4A_7C15
        hash ^= hash >> 29
    }

    /// “) ↓ ”: how the words end that Claude Code lays over the last row of its text.
    private static let arrow: [UInt8] = [0x29, 0x20, 0xE2, 0x86, 0x93, 0x20]

    /// How many bytes at the end of this text, which goes to the right edge, are a
    /// piece of a scroll bar: programs draw one with lines from top to bottom, with
    /// blocks, and with an arrow at either end.
    private static func bar(_ text: ArraySlice<UInt8>) -> Int {
        if text.last == 0x7C { return 1 }
        let sign = Array(text.suffix(3))
        guard sign.count == 3, sign[0] == 0xE2 else { return 0 }
        switch 0x2000 | UInt32(sign[1] & 0x3F) << 6 | UInt32(sign[2] & 0x3F) {
        case 0x2502, 0x2503, 0x2506, 0x2507, 0x250A, 0x250B, 0x254E, 0x254F, 0x2551, 0x2575, 0x2577, 0x2579, 0x257B,
            0x257D, 0x257F, 0x2580...0x259F, 0x25AE, 0x25AF, 0x25B2, 0x25BC:
            return 3
        default: return 0
        }
    }

    /// The rows of the grid, to be drawn one by one while the text glides.
    func rows(of screen: Screen) -> [DrawnRow] {
        let frame = screen.frame
        let runs = Array(UnsafeBufferPointer(start: frame.runs, count: frame.runCount))
        let text = Array(UnsafeBufferPointer(start: frame.text.data, count: frame.text.count))
        if frame.imageCount > 0 { keepImages(of: screen) }
        let images = UnsafeBufferPointer(start: frame.images, count: frame.imageCount).compactMap { place in
            image(place).map { (place: place, image: $0) }
        }
        let count = Int(frame.rows)
        var marks = [ReelRow]()
        marks.reserveCapacity(count)
        var starts = [Int]()
        starts.reserveCapacity(count + 1)
        var next = 0
        for row in 0..<count {
            starts.append(next)
            var mark = ReelRow()
            var ground: (first: UInt16, end: UInt16, color: UInt32, points: Bool)?
            // How much of “) ↓ ” the text on that ground ends with.
            var told = 0
            func lies(_ ground: (first: UInt16, end: UInt16, color: UInt32, points: Bool)) {
                Self.mix(&mark.ground, UInt64(ground.first) | UInt64(ground.end) << 16 | 1 << 40)
                let isIn = ground.first > 0 && ground.end < frame.columns
                if isIn || ground.points, (ground.first..<ground.end).contains(frame.columns / 2) {
                    mark.middle = UInt64(ground.color)
                    mark.points = told >= 5
                }
            }
            if frame.reverse != 0 { Self.mix(&mark.look, 1) }
            while next < runs.count, Int(runs[next].row) == row {
                let run = runs[next]
                next += 1
                Self.mix(&mark.look, UInt64(run.fg) | UInt64(run.bg) << 32)
                Self.mix(
                    &mark.look,
                    UInt64(run.underlineColor) | UInt64(run.attrs) << 32 | UInt64(run.underline) << 40
                        | UInt64(run.col) << 48)
                let start = Int(run.offset)
                let length = Int(run.length)
                let single = length == Int(run.columns)
                let atEdge = Int(run.col) + Int(run.columns) == Int(frame.columns)
                let words = length - (atEdge ? Self.bar(text[start..<start + length]) : 0)
                if words < length { Self.mix(&mark.bar, UInt64(run.fg)) }
                let color = run.attrs & 16 != 0 ? ~run.fg : run.bg
                let goesOn = ground.map { $0.color == color && $0.end == run.col } ?? false
                if !goesOn {
                    if let last = ground { lies(last) }
                    told = 0
                }
                var points = false
                for index in 0..<length {
                    let byte = UInt64(text[start + index])
                    Self.mix(&mark.look, byte)
                    let isNext = told < Self.arrow.count && text[start + index] == Self.arrow[told]
                    told = isNext ? told + 1 : byte == 0x29 ? 1 : 0
                    // “↓”
                    if byte == 0x93, index > 1, text[start + index - 1] == 0x86, text[start + index - 2] == 0xE2 {
                        points = true
                    }
                    // The same words are the same however they are colored, and
                    // wherever that divides them.
                    if index >= words {
                        Self.mix(&mark.bar, byte)
                    } else if byte != 0x20, run.attrs & 32 == 0 {
                        Self.mix(&mark.words, byte | UInt64(Int(run.col) + (single ? index : 0) + 1) << 8)
                    }
                }
                if goesOn {
                    ground?.end = run.col + run.columns
                    if points { ground?.points = true }
                } else {
                    ground = color == 0 ? nil : (run.col, run.col + run.columns, color, points)
                }
            }
            if let last = ground { lies(last) }
            for (place, image) in images where rect(of: place, size: image.size, scale: 1).intersects(line(row)) {
                Self.mix(&mark.look, place.serial)
                Self.mix(
                    &mark.look,
                    UInt64(bitPattern: Int64(row) - Int64(place.row) + Int64(place.atY)) << 32
                        | UInt64(place.offsetX &+ place.atX))
                Self.mix(&mark.look, UInt64(place.x) | UInt64(place.y) << 32)
            }
            marks.append(mark)
        }
        starts.append(next)
        let ink = GridInk(
            text: text, runs: runs, starts: starts, columns: Int(frame.columns), reverse: frame.reverse != 0,
            images: images, caret: frame.cursor == 0 ? nil : (Int(frame.row), Int(frame.column), frame.cursor))
        return marks.enumerated().map { DrawnRow(row: $1, ink: RowInk(grid: ink, row: $0)) }
    }

    /// The last row whose words point down, on a ground of their own in its middle: so Claude
    /// Code says that its text goes on below.
    func pointsDown(_ screen: Screen) -> Int? {
        let text = UnsafeBufferPointer(start: screen.frame.text.data, count: screen.frame.text.count)
        guard let start = text.baseAddress, memmem(start, text.count, Self.arrow, Self.arrow.count - 1) != nil
        else { return nil }
        return rows(of: screen).lastIndex { $0.row.points }
    }

    private func line(_ row: Int) -> CGRect {
        CGRect(x: 0, y: CGFloat(row) * cell.height, width: .greatestFiniteMagnitude, height: cell.height)
    }

    /// One row, as wide as what stands in it, as the whole grid shows it.
    func picture(of row: RowInk, caret: Bool, scale: CGFloat, ratio: CGFloat) -> CGImage? {
        let (grid, number) = (row.grid, row.row)
        guard grid.starts.indices.contains(number + 1) else { return nil }
        let runs = grid.starts[number]..<grid.starts[number + 1]
        let images = grid.images.filter {
            rect(of: $0.place, size: $0.image.size, scale: scale).intersects(line(number))
        }
        var columns = grid.reverse || !images.isEmpty ? grid.columns : 0
        if let last = grid.runs[runs].last { columns = max(columns, Int(last.col) + Int(last.columns)) }
        if caret, let mark = grid.caret { columns = max(columns, mark.column + 1) }
        columns = min(columns, grid.columns)
        let width = Int((CGFloat(columns) * cell.width * ratio * scale).rounded(.up))
        let height = Int((cell.height * ratio * scale).rounded(.up))
        guard width > 0, height > 0, width <= 16_384, height <= 4_096,
            let space = CGColorSpace(name: CGColorSpace.sRGB),
            let context = CGContext(
                data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        else { return nil }
        context.setFillColor((grid.reverse ? foreground : background).cgColor)
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        // As a view's own: from the top left down, in points.
        context.translateBy(x: 0, y: CGFloat(height))
        context.scaleBy(x: scale * ratio, y: -scale * ratio)
        context.translateBy(x: 0, y: -CGFloat(number) * cell.height)
        context.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        context.setShouldAntialias(true)
        context.setShouldSmoothFonts(true)
        func pictures(_ wanted: (MSImage) -> Bool) {
            guard !images.isEmpty else { return }
            UIGraphicsPushContext(context)
            for (place, image) in images where wanted(place) { draw(image, as: place, scale: scale) }
            UIGraphicsPopContext()
        }
        pictures { $0.z < 0 }
        grid.runs.withUnsafeBufferPointer { all in
            grid.text.withUnsafeBufferPointer { text in
                draw(UnsafeBufferPointer(rebasing: all[runs]), text: text, reverse: grid.reverse, using: context)
            }
        }
        pictures { $0.z >= 0 }
        if caret, let mark = grid.caret {
            drawCaret(
                in: CGRect(
                    x: CGFloat(mark.column) * cell.width, y: CGFloat(mark.row) * cell.height, width: cell.width,
                    height: cell.height), style: mark.style, using: context)
        }
        return context.makeImage()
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

    /// Their numbers are the screen's own: those of another are not mixed up
    /// with them.
    private func keepImages(of screen: Screen) {
        guard previous !== screen else { return }
        imageCache.removeAllObjects()
        previous = screen
    }

    private func drawImage(_ p: MSImage, scale: CGFloat) {
        if let image = image(p) { draw(image, as: p, scale: scale) }
    }

    /// The image itself, whose bytes are only lent.
    private func image(_ p: MSImage) -> UIImage? {
        if let cached = imageCache.object(forKey: NSNumber(value: p.serial)) { return cached }
        guard p.width > 0, p.height > 0, UInt64(p.width) * UInt64(p.height) <= 16 << 20 else { return nil }
        let cg: CGImage?
        if p.format == 2 {
            let data = p.bytes.bytes
            guard let source = CGImageSourceCreateWithData(data as CFData, nil),
                let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
                info[kCGImagePropertyPixelWidth] as? Int == Int(p.width),
                info[kCGImagePropertyPixelHeight] as? Int == Int(p.height)
            else { return nil }
            cg = CGImageSourceCreateImageAtIndex(source, 0, nil)
        } else {
            let componentCount = p.format == 0 ? 3 : 4
            guard p.bytes.count == componentCount * Int(p.width) * Int(p.height),
                let source = CGDataProvider(data: p.bytes.bytes as CFData)
            else { return nil }
            let alpha: CGImageAlphaInfo = p.format == 0 ? .none : .last
            cg = CGImage(
                width: Int(p.width), height: Int(p.height), bitsPerComponent: 8,
                bitsPerPixel: componentCount * 8, bytesPerRow: componentCount * Int(p.width),
                space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGBitmapInfo(rawValue: alpha.rawValue),
                provider: source, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
        }
        guard let cg else { return nil }
        let image = UIImage(cgImage: cg)
        imageCache.setObject(
            image, forKey: NSNumber(value: p.serial), cost: cg.width * cg.height * max(4, cg.bitsPerPixel / 8))
        return image
    }

    private func cropped(_ image: UIImage, _ p: MSImage) -> UIImage {
        let source = CGRect(x: CGFloat(p.x), y: CGFloat(p.y), width: CGFloat(p.w), height: CGFloat(p.h))
        return image.cgImage?.cropping(to: source).map { UIImage(cgImage: $0) } ?? image
    }

    /// Where an image stands in the grid.
    private func rect(of p: MSImage, size: CGSize, scale: CGFloat) -> CGRect {
        let width = p.fitX > 0 ? CGFloat(p.fitX) * cell.width : size.width / scale
        let height = p.fitY > 0 ? CGFloat(p.fitY) * cell.height : size.height / scale
        let w = p.fitX == 0 && p.fitY != 0 ? height * size.width / size.height : width
        let h = p.fitY == 0 && p.fitX != 0 ? width * size.height / size.width : height
        return CGRect(
            x: CGFloat(p.col) * cell.width + CGFloat(p.offsetX) / scale,
            y: CGFloat(p.row) * cell.height + CGFloat(p.offsetY) / scale, width: w, height: h)
    }

    /// An image shown on the cells a program printed for it: the whole of it
    /// fit in the middle of its box, of which only these cells are seen.
    private func draw(_ image: UIImage, on p: MSImage) {
        guard let context = UIGraphicsGetCurrentContext() else { return }
        let cells = CGRect(
            x: CGFloat(p.col) * cell.width, y: CGFloat(p.row) * cell.height,
            width: CGFloat(p.columns) * cell.width, height: CGFloat(p.rows) * cell.height)
        let box = CGRect(
            x: cells.minX - CGFloat(p.atX) * cell.width, y: cells.minY - CGFloat(p.atY) * cell.height,
            width: CGFloat(p.boxX) * cell.width, height: CGFloat(p.boxY) * cell.height)
        let by = min(box.width / image.size.width, box.height / image.size.height)
        let (width, height) = (image.size.width * by, image.size.height * by)
        context.saveGState()
        context.clip(to: cells)
        image.draw(in: CGRect(x: box.midX - width / 2, y: box.midY - height / 2, width: width, height: height))
        context.restoreGState()
    }

    private func draw(_ image: UIImage, as p: MSImage, scale: CGFloat) {
        if p.boxX > 0, p.boxY > 0 { return draw(image, on: p) }
        let part = cropped(image, p)
        part.draw(in: rect(of: p, size: part.size, scale: scale))
    }
}
