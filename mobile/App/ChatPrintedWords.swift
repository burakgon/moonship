import MoonshipBridge
import SwiftUI

/// How the words that a command printed are drawn in the chat: in the colours and the looks its program gave
/// them, each as far as it can be read on the ground it lies on. Programs choose their colours for a Terminal:
/// one that could not be read here is as much nearer to the chat's own ink as it needs, and words on a colour of
/// their own, as a badge's, are black or white where theirs do not show.
struct PrintedLook: Equatable {
    var palette = Theme.dark.palette
    /// The ink of words without a look, what they lie on, and the strongest ink there is on that.
    var plain: UInt32, ground: UInt32, strong: UInt32

    /// On the plane of a step, or `sheet`, on the page of all it printed; `quiet` where a command stands over it.
    @MainActor init(_ theme: Theme, contrast: ColorSchemeContrast, sheet: Bool = false, quiet: Bool = true) {
        palette = theme.palette
        strong = theme.foreground
        ground = sheet ? theme.raisedSheetRGB : theme.planeRGB(.raised, contrast: contrast)
        plain = quiet ? (theme.isDark ? 0x8e8e93 : 0x646876) : theme.foreground
    }

    init(palette: [UInt32], plain: UInt32, ground: UInt32, strong: UInt32) {
        (self.palette, self.plain, self.ground, self.strong) = (palette, plain, ground, strong)
    }

    private func rgb(_ tint: Printed.Tint) -> UInt32 {
        switch tint {
        case .mixed(let rgb): rgb
        case .named(let n) where palette.indices.contains(n): palette[n]
        case .named(let n) where n < 16: strong
        case .named(let n): Theme.dark.indexed(min(n, 255))
        }
    }

    /// The colour of a word, and of the ground under it, where it has one of its own.
    func inks(_ pen: Printed.Pen) -> (ink: UInt32, under: UInt32?) {
        var (ink, under) = (pen.ink.map(rgb), pen.ground.map(rgb))
        if pen.inverse { (ink, under) = (under ?? ground, ink ?? plain) }
        let on = under ?? ground
        var color = plain
        if let ink, under == nil {
            color = Self.readable(ink, on: on, strong: strong, least: 4.5)
        } else if let ink, Theme.contrast(ink, on) >= 3 {
            color = ink
        } else if under != nil {
            color = Theme.luminance(on) > 0.3 ? 0x1f2328 : 0xffffff
        }
        if pen.dim { color = Self.readable(Self.between(on, color, 0.65), on: on, strong: color, least: 3) }
        return (color, under)
    }

    /// `ink`, or as little of the way from it to `strong` as it takes to be read on a ground.
    private static func readable(_ ink: UInt32, on ground: UInt32, strong: UInt32, least: Double) -> UInt32 {
        (0...20).lazy.map { between(ink, strong, Double($0) / 20) }.first { Theme.contrast($0, ground) >= least } ?? strong
    }

    /// The colour `t` of the way from one to another.
    private static func between(_ from: UInt32, _ to: UInt32, _ t: Double) -> UInt32 {
        [16, 8, 0].reduce(0) { all, shift in
            let (a, b) = (Double((from >> shift) & 255), Double((to >> shift) & 255))
            return all << 8 | UInt32((a + t * (b - a)).rounded())
        }
    }

    /// Lines as they are drawn, one under the other. Of words without a look nothing is said: their ink is the
    /// view's.
    func words(_ lines: some Collection<[Printed.Run]>) -> AttributedString {
        var words = AttributedString()
        for (k, line) in lines.enumerated() {
            if k > 0 { words += AttributedString("\n") }
            for run in line {
                var piece = AttributedString(run.words)
                if run.pen != Printed.Pen() {
                    let (ink, under) = inks(run.pen)
                    piece.foregroundColor = Color(rgb: ink)
                    if let under { piece.backgroundColor = Color(rgb: under) }
                    var intent = InlinePresentationIntent()
                    if run.pen.bold { intent.insert(.stronglyEmphasized) }
                    if run.pen.italic { intent.insert(.emphasized) }
                    if !intent.isEmpty { piece.inlinePresentationIntent = intent }
                    if run.pen.underline { piece.underlineStyle = .single }
                    if run.pen.strike { piece.strikethroughStyle = .single }
                }
                words += piece
            }
        }
        return words
    }
}

/// The lines of outputs, each read once: a step that is drawn anew has mostly printed nothing more.
@MainActor enum PrintedLines {
    private final class Lines {
        let all: [[Printed.Run]]
        init(_ all: [[Printed.Run]]) { self.all = all }
    }
    private static let known: NSCache<NSString, Lines> = {
        let known = NSCache<NSString, Lines>()
        known.countLimit = 60
        return known
    }()

    static func of(_ out: String) -> [[Printed.Run]] {
        if let read = known.object(forKey: out as NSString) { return read.all }
        let lines = Printed.lines(out)
        known.setObject(Lines(lines), forKey: out as NSString)
        return lines
    }
}

extension Collection where Element == Printed.Run {
    /// Its letters alone.
    var words: String { map(\.words).joined() }
    /// How many letters of a fixed type it is as wide as.
    var columns: Int { reduce(0) { $0 + $1.words.reduce(0) { $0 + $1.columns } } }

    /// In rows of so many letters of a fixed type, each cut where it is full, as a Terminal does it. One that holds
    /// nothing is a row, too.
    func rows(of letters: Int) -> [[Printed.Run]] {
        var (rows, used) = ([[Printed.Run]()], 0)
        for run in self {
            var piece = ""
            func close() {
                if !piece.isEmpty { rows[rows.count - 1].append(Printed.Run(piece, run.pen)) }
                piece = ""
            }
            for letter in run.words {
                let wide = letter == "\t" ? 8 - used % 8 : letter.columns
                if used + wide > letters, used > 0 {
                    close()
                    rows.append([])
                    used = 0
                }
                piece += letter == "\t" ? String(repeating: " ", count: Swift.min(wide, letters)) : String(letter)
                used += wide
            }
            close()
        }
        return rows
    }

    /// In pieces of so many letters, the first of which has what is left over.
    func pieces(of letters: Int) -> [[Printed.Run]] {
        let all = reduce(0) { $0 + $1.words.count }
        guard all > letters else { return [Array(self)] }
        var (pieces, room) = ([[Printed.Run]()], all % letters == 0 ? letters : all % letters)
        for run in self {
            var rest = run.words[...]
            while !rest.isEmpty {
                if room == 0 {
                    pieces.append([])
                    room = letters
                }
                let piece = rest.prefix(room)
                pieces[pieces.count - 1].append(Printed.Run(String(piece), run.pen))
                room -= piece.count
                rest = rest[piece.endIndex...]
            }
        }
        return pieces
    }

    /// Its first or its last letters.
    func cut(to letters: Int, end: Bool) -> [Printed.Run] {
        var (out, room) = ([Printed.Run](), letters)
        for run in end ? Array(reversed()) : Array(self) where room > 0 {
            let words = end ? run.words.suffix(room) : run.words.prefix(room)
            out.append(Printed.Run(String(words), run.pen))
            room -= words.count
        }
        return end ? out.reversed() : out
    }
}

extension Character {
    /// How many letters of a fixed type it is as wide as.
    var columns: Int {
        guard !isASCII else { return 1 }
        return unicodeScalars.map { scalar in
            switch scalar.value {
            case 0x1100...0x115f, 0x2e80...0xa4cf, 0xac00...0xd7a3, 0xf900...0xfaff, 0xfe30...0xfe6f, 0xff00...0xff60,
                0xffe0...0xffe6, 0x1f000...0x3fffd:
                2
            default: scalar.properties.isEmojiPresentation ? 2 : 1
            }
        }.max() ?? 1
    }
}

/// The last rows of a command that runs, as they come: a line that is longer than the chat is wide goes on in
/// the next, and so many of them and no more stand there from then on, so that nothing under them moves.
struct ChatLiveTail: View {
    let out: String
    var most = 5
    /// How much of the chat's width is beside it.
    var beside: CGFloat = 0
    @Environment(\.chatWidth) private var width
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast
    @ScaledMetric(relativeTo: .body) private var size = ChatType.output
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    private static let inset: CGFloat = 12

    /// Whether a command printed anything yet that can be seen.
    static func says(_ out: String) -> Bool { !Printed.words(out).allSatisfy(\.isWhitespace) }

    /// The last rows of an output: of its last lines alone, however long all of it is.
    static func rows(_ out: String, letters: Int, most: Int) -> [[Printed.Run]] {
        let (all, near) = (out.utf8, 8_000)
        var end = all.suffix(near)
        if all.count > near {
            // From a line's beginning on, or in the middle of one that is longer than that.
            if let at = end.dropLast().firstIndex(of: 10) {
                end = end[end.index(after: at)...]
            } else {
                end = end.drop { $0 & 0xc0 == 0x80 }
            }
        }
        var rows = [[Printed.Run]]()
        for line in Printed.lines(String(decoding: end, as: UTF8.self)).reversed() {
            rows = line.rows(of: letters) + rows
            if rows.count >= most { break }
        }
        return Array(rows.suffix(most))
    }

    var body: some View {
        let room = min(width > 0 ? width - 2 * Measure.edge : 340, measure) - beside - 2 * Self.inset
        let letter = UIFont.monospacedSystemFont(ofSize: size, weight: .regular).advance
        let look = PrintedLook(theme, contrast: contrast)
        VStack(alignment: .leading, spacing: 3) {
            ForEach(Array(Self.rows(out, letters: max(16, Int(room / letter)), most: most).enumerated()), id: \.offset) { _, row in
                Text(row.isEmpty ? AttributedString(" ") : look.words([row]))
                    .chatFont(size: ChatType.output, design: .monospaced).foregroundStyle(Ink.secondary).lineLimit(1)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Self.inset).padding(.vertical, 10)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("chat-live-output")
    }
}

extension UIFont {
    /// How wide each letter of a fixed type is.
    var advance: CGFloat { ("0" as NSString).size(withAttributes: [.font: self]).width }
}
