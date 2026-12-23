import CoreText
import UIKit

/// A diagram or a formula as `draw/` gives it, shapes and words, painted with
/// the system's own drawing. It is as large as words of `points` ask for.
struct Drawing: @unchecked Sendable {
    // Unchecked for its paths, colours and lines of words: none of them
    // changes once it is made.
    private enum Item {
        case shape(CGPath, fill: CGColor?, stroke: Stroke?, holes: [CGRect])
        case words(Words)
    }

    private struct Stroke {
        let color: CGColor
        let width: CGFloat
        let dash: [CGFloat]
        let round: Bool
    }

    private struct Words {
        let line: CTLine
        let at: CGPoint
        /// How far before that point it begins.
        let before: CGFloat
        /// How much narrower it is set, to stay in its room.
        let narrow: CGFloat
        /// Clockwise, in radians.
        let turn: CGFloat
    }

    static let points: CGFloat = 14
    /// The highest one is among the words of a chat.
    static let highest: CGFloat = 2400
    /// The most pixels a picture of one has, and how much room all of an
    /// answer take together, in points across and down.
    static let most: (pixels: CGFloat, room: CGFloat) = (10_000_000, 5_300_000)

    /// What it is: "flowchart", "sequence" and so on, or "formula".
    let kind: String
    let size: CGSize
    /// How far down a formula the line of its words lies.
    let base: CGFloat
    /// All of it is in the colour of words.
    let plain: Bool
    /// Which one of all that were made.
    let id = UUID()
    private var items: [Item]

    /// How much there is to paint.
    var weight: Int { items.count }

    /// The room it takes, with nothing in it.
    var room: Drawing {
        var room = self
        room.items = []
        return room
    }

    init?(_ said: [String: Any], ink: UInt32) {
        guard let kind = said["kind"] as? String, let width = Self.number(said["w"]), width > 0,
            let height = Self.number(said["h"]), height > 0, let items = said["items"] as? [[String: Any]]
        else { return nil }
        self.kind = kind
        size = CGSize(width: width, height: height)
        base = Self.number(said["base"]) ?? height
        self.items = items.compactMap(Self.item)
        let words = Self.hex(ink) + "ff"
        plain = items.allSatisfy { ($0["f"] as? String ?? words) == words && ($0["s"] as? String ?? words) == words }
    }

    /// A colour as the library reads it.
    static func hex(_ rgb: UInt32) -> String {
        let digits = String(rgb & 0xffffff, radix: 16)
        return String(repeating: "0", count: 6 - digits.count) + digits
    }

    private static func number(_ value: Any?) -> CGFloat? { (value as? NSNumber).map { CGFloat($0.doubleValue) } }

    private static func color(_ value: Any?) -> CGColor? {
        guard let text = value as? String, let v = UInt32(text, radix: 16) else { return nil }
        func part(_ shift: UInt32) -> CGFloat { CGFloat(v >> shift & 0xff) / 255 }
        return CGColor(srgbRed: part(24), green: part(16), blue: part(8), alpha: part(0))
    }

    private static func item(_ item: [String: Any]) -> Item? {
        if let steps = item["d"] as? String {
            let holes = (item["holes"] as? [[NSNumber]] ?? []).filter { $0.count == 4 }.map { hole in
                let side = hole.map(\.doubleValue)
                return CGRect(x: side[0], y: side[1], width: side[2], height: side[3])
            }
            let stroke = color(item["s"]).map {
                Stroke(
                    color: $0, width: number(item["w"]) ?? 1,
                    dash: (item["dash"] as? [NSNumber] ?? []).map { CGFloat($0.doubleValue) },
                    round: item["round"] as? Bool ?? false)
            }
            return .shape(path(steps), fill: color(item["f"]), stroke: stroke, holes: holes)
        }
        guard let text = item["t"] as? String, let x = number(item["x"]), let y = number(item["y"]),
            let size = number(item["z"]), let ink = color(item["f"])
        else { return nil }
        let font = font(size, bold: item["b"] as? Bool ?? false, italic: item["i"] as? Bool ?? false)
        let line = line(text, [kCTFontAttributeName: font, kCTForegroundColorAttributeName: ink])
        let wide = CGFloat(CTLineGetTypographicBounds(line, nil, nil, nil))
        let room = number(item["room"]) ?? 0
        // 0 from its start, 1 about its middle, 2 to its end.
        let anchor = CGFloat(item["a"] as? Int ?? 0)
        return .words(
            Words(
                line: line, at: CGPoint(x: x, y: y), before: wide * anchor / 2,
                narrow: room > 0 && wide > room ? room / wide : 1, turn: (number(item["turn"]) ?? 0) * .pi / 180))
    }

    private static func line(_ text: String, _ attributes: [CFString: Any]) -> CTLine {
        let key = { (name: CFString) in NSAttributedString.Key(name as String) }
        let named = Dictionary(uniqueKeysWithValues: attributes.map { (key($0), $1) })
        return CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: named))
    }

    /// "M1 2L3 4C1 2 3 4 5 6Z": where to begin, lines, curves and the way back.
    private static func path(_ steps: String) -> CGPath {
        let path = CGMutablePath()
        let bytes = steps.utf8
        var letter: UInt8 = 0
        var numbers: [CGFloat] = []
        var from: String.UTF8View.Index?
        func number(to end: String.UTF8View.Index) {
            if let start = from { numbers.append(CGFloat(Double(steps[start..<end]) ?? 0)) }
            from = nil
        }
        func point(_ n: Int) -> CGPoint { CGPoint(x: numbers[n], y: numbers[n + 1]) }
        func step() {
            switch (letter, numbers.count) {
            case (UInt8(ascii: "M"), 2): path.move(to: point(0))
            case (UInt8(ascii: "L"), 2): path.addLine(to: point(0))
            case (UInt8(ascii: "C"), 6): path.addCurve(to: point(4), control1: point(0), control2: point(2))
            case (UInt8(ascii: "Z"), _) where !path.isEmpty: path.closeSubpath()
            default: break
            }
            numbers.removeAll(keepingCapacity: true)
        }
        var at = bytes.startIndex
        while at != bytes.endIndex {
            switch bytes[at] {
            case UInt8(ascii: "A")...UInt8(ascii: "Z"):
                number(to: at)
                step()
                letter = bytes[at]
            case UInt8(ascii: " "): number(to: at)
            default: if from == nil { from = at }
            }
            at = bytes.index(after: at)
        }
        number(to: at)
        step()
        return path
    }

    private static func font(_ size: CGFloat, bold: Bool, italic: Bool) -> CTFont {
        let font = UIFont.systemFont(ofSize: size, weight: bold ? .semibold : .regular) as CTFont
        guard italic else { return font }
        return CTFontCreateCopyWithSymbolicTraits(font, size, nil, .traitItalic, .traitItalic) ?? font
    }

    // MARK: Painting

    /// Paints it at its own size, Y downwards, into a context set so.
    func paint(in context: CGContext) {
        for item in items {
            context.saveGState()
            switch item {
            case .shape(let path, let fill, let stroke, let holes):
                if !holes.isEmpty {
                    // All but the holes: around everything, and each hole out of it.
                    let around = CGMutablePath()
                    around.addRect(CGRect(origin: .zero, size: size).insetBy(dx: -50, dy: -50))
                    around.addRects(holes)
                    context.addPath(around)
                    context.clip(using: .evenOdd)
                }
                if let fill {
                    context.addPath(path)
                    context.setFillColor(fill)
                    context.fillPath()
                }
                if let stroke {
                    context.addPath(path)
                    context.setStrokeColor(stroke.color)
                    context.setLineWidth(stroke.width)
                    context.setLineCap(stroke.round ? .round : .butt)
                    context.setLineJoin(.round)
                    if !stroke.dash.isEmpty { context.setLineDash(phase: 0, lengths: stroke.dash) }
                    context.strokePath()
                }
            case .words(let words):
                context.translateBy(x: words.at.x, y: words.at.y)
                if words.turn != 0 { context.rotate(by: words.turn) }
                context.scaleBy(x: words.narrow, y: -1)
                context.textMatrix = .identity
                context.textPosition = CGPoint(x: -words.before, y: 0)
                CTLineDraw(words.line, context)
            }
            context.restoreGState()
        }
    }

    /// How much larger or smaller it is among words of so many points: no
    /// higher than any is, and no wider than its room.
    func fit(_ points: CGFloat, room: CGFloat = .infinity) -> CGFloat {
        min(points / Self.points, room / size.width, Self.highest / size.height)
    }

    /// The most pixels a point has in a picture of this size.
    static func finest(_ size: CGSize) -> CGFloat {
        min(8000 / max(size.width, size.height), (most.pixels / (size.width * size.height)).squareRoot())
    }

    /// How much smaller those of an answer are that would take so much room
    /// together: 1 for any that is meant to be read. In steps, so that one
    /// more does not have each of them painted anew.
    static func share(of room: CGFloat) -> CGFloat {
        var share: CGFloat = 1
        while room * share * share > most.room { share *= 0.7 }
        return share
    }

    /// A picture of it `by` times as large, of so many pixels a point; with
    /// a ground, as much of that `around` it.
    func picture(by: CGFloat, scale: CGFloat, ground: UInt32? = nil, around: CGFloat = 0) -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        format.scale = scale
        // Four bytes a pixel: none of its colours needs more.
        format.preferredRange = .standard
        format.opaque = ground != nil
        let whole = CGSize(width: (size.width + 2 * around) * by, height: (size.height + 2 * around) * by)
        return UIGraphicsImageRenderer(size: whole, format: format).image { renderer in
            let context = renderer.cgContext
            if let ground {
                // Past its edges: its last pixels may be its own in part alone.
                context.setFillColor(UIColor(rgb: ground).cgColor)
                context.fill([CGRect(origin: .zero, size: whole).insetBy(dx: -1, dy: -1)])
            }
            context.scaleBy(x: by, y: by)
            context.translateBy(x: around, y: around)
            paint(in: context)
        }
    }

    // MARK: Asking

    /// How wide the system's font sets each letter of a text, in thousandths
    /// of its size: what the library lays out with.
    private static func widths(of text: String) -> [String: Any] {
        var more: [String: [Int]] = [:]
        for letter in Set(text.unicodeScalars) where letter.value >= 0x7f && more.count < 2000 {
            more[String(letter)] = [wide(String(letter), bold: false), wide(String(letter), bold: true)]
        }
        return ["plain": plainWidths, "bold": boldWidths, "more": more]
    }
    private static let ascii = (UInt8(0x20)...0x7e).map { String(UnicodeScalar($0)) }
    private static let plainWidths = ascii.map { wide($0, bold: false) }
    private static let boldWidths = ascii.map { wide($0, bold: true) }

    private static func wide(_ letter: String, bold: Bool) -> Int {
        let line = line(letter, [kCTFontAttributeName: font(points, bold: bold, italic: false)])
        return Int((CTLineGetTypographicBounds(line, nil, nil, nil) * 1000 / points).rounded())
    }

    /// Has a text drawn, on the thread this is called on: a diagram may take
    /// it two seconds.
    static func drawn(
        _ what: ChatDrawing.What, _ text: String, in colors: ChatDrawing.Colors
    ) -> Result<Drawing, ChatDrawing.Why> {
        var ask: [String: Any] = [
            "what": what.rawValue, "text": text, "dark": colors.dark, "paper": hex(colors.paper),
            "ink": hex(colors.ink), "accent": hex(colors.accent), "widths": widths(of: text),
        ]
        if what == .diagram {
            // The day it is here, for the plan that marks it.
            let now = Date.now
            ask["now"] = Int64((now.timeIntervalSince1970 + Double(TimeZone.current.secondsFromGMT(for: now))) * 1000)
        }
        guard let asked = try? JSONSerialization.data(withJSONObject: ask) else { return .failure(.failed) }
        let said = asked.withUnsafeBytes { moonship_draw($0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
        guard let said else { return .failure(.failed) }
        defer { moonship_draw_free(said) }
        let bytes = Data(bytesNoCopy: said, count: strlen(said), deallocator: .none)
        guard let answer = try? JSONSerialization.jsonObject(with: bytes) as? [String: Any]
        else { return .failure(.failed) }
        guard let drawing = Drawing(answer, ink: colors.ink) else { return .failure(ChatDrawing.Why(answer)) }
        return .success(drawing)
    }
}
