import MoonshipBridge
import SwiftUI

/// A chat's Markdown as blocks: the shared subset, drawn by the app.
struct ChatMarkdownView: View {
    let blocks: [MarkdownBlock]
    /// Who said it, for VoiceOver at its first words: "Claude Code said, …".
    var said: String?
    /// Where each of them stands in a plan, whose lines take notes.
    var places = [MarkdownPlace]()
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.chatWidth) private var width
    @Environment(ChatDrawingLook.self) private var look: ChatDrawingLook?
    @ChatMetric private var text = ChatType.text
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    var body: some View {
        ChatBlocks(blocks: blocks, said: said, places: places).environment(\.drawingShare, share)
            .environment(\.chatNotes, ChatNotes(blocks))
            .coordinateSpace(.named(PlanLines.column))
    }

    /// How much smaller all that is drawn in it is than its words ask for:
    /// every place counts, with the most room it may take there.
    private var share: CGFloat {
        let drawings = look == nil ? [] : blocks.flatMap(\.drawings)
        guard !drawings.isEmpty else { return 1 }
        let colors = ChatDrawing.Colors(theme, contrast: contrast)
        let column = ChatType.room(width, measure: measure)
        let rooms = drawings.map { drawing -> CGFloat in
            guard let drawn = ChatDrawings.shared.one(drawing.what, drawing.text, in: colors).drawn else { return 0 }
            let (wide, high) = (drawn.size.width, drawn.size.height)
            switch drawing.what {
            case .diagram:
                let by = drawn.fit(text, room: column)
                return wide * by * high * by
            case .block:
                let by = drawn.fit(text)
                return wide * by * high * by
            case .line:
                // As in the largest heading; and its line is as high as it
                // is, however narrow that is.
                let by = drawn.fit(
                    text * ChatType.heading(1) / ChatType.text, room: max(column, ChatSpans.widestFormula))
                return max(wide, high) * by * high * by
            }
        }
        return Drawing.share(of: rooms.reduce(0, +))
    }
}

/// The blocks of an answer, or of what stands within one of them.
private struct ChatBlocks: View {
    let blocks: [MarkdownBlock]
    var said: String?
    var places = [MarkdownPlace]()
    var path = [Int]()

    var body: some View {
        VStack(alignment: .leading, spacing: ChatType.between) {
            ForEach(blocks.indices, id: \.self) { index in
                let place = places.indices.contains(index) ? places[index] : nil
                let block = ChatBlockView(
                    block: blocks[index], said: index == 0 ? said : nil, place: place, path: path + [index])
                Group {
                    if let place, !blocks[index].holdsBlocks {
                        PlanBlock(lines: place.lines) { block }
                    } else {
                        // Words come to the end of an answer: what stands over them is as it was.
                        block.equatable()
                    }
                }
                // A heading stands nearer to what it heads than to what is over it.
                .padding(.top, index > 0 && blocks[index].isHeading ? 6 : 0)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A chat's type follows the reader's text size, as Messages does.
struct ChatFont: ViewModifier {
    @ScaledMetric private var size: CGFloat
    let weight: Font.Weight
    let design: Font.Design
    let digits: Bool
    @Environment(\.chatLooks) private var looks

    init(size: CGFloat, weight: Font.Weight, design: Font.Design, digits: Bool) {
        _size = ScaledMetric(wrappedValue: size, relativeTo: .body)
        self.weight = weight
        self.design = design
        self.digits = digits
    }

    func body(content: Content) -> some View {
        let size = size * looks.scale * (design == .monospaced ? looks.codeScale : 1)
        let font = Font.system(size: size, weight: weight, design: design)
        content.font(digits ? font.monospacedDigit() : font)
    }
}

extension View {
    func chatFont(
        size: CGFloat, weight: Font.Weight = .regular, design: Font.Design = .default, digits: Bool = false
    ) -> some View {
        modifier(ChatFont(size: size, weight: weight, design: design, digits: digits))
    }
}

/// The type of a chat on a phone, at the standard text size: words 17 on 22,
/// as the system sets them; a line of work two points smaller; its times and
/// counts, and commands, smaller again.
enum ChatType {
    static let text: CGFloat = 17
    /// Between the lines of words, over the font's own.
    static let leading: CGFloat = 2
    /// A line of work, a note, what a turn folds to.
    static let line: CGFloat = 15
    /// A time, a count, and what a step acted on.
    static let small: CGFloat = 13
    static let code: CGFloat = 13
    /// The last lines of a command that runs.
    static let output: CGFloat = 12
    /// Between two paragraphs.
    static let between: CGFloat = 10
    /// The height of a line of work: a step, a thought, what a row of them folds to.
    static let row: CGFloat = 34
    /// The mark at a line of work's start, and from it to the line's words.
    static let mark: CGFloat = 20
    static let gap: CGFloat = 8
    /// The reading column at the standard text size: lines of about seventy
    /// characters, centred on a wide screen. It grows with the text.
    static let measure: CGFloat = 600

    static func heading(_ level: Int) -> CGFloat { [22, 20, 18, 17, 17, 17][min(5, max(0, level - 1))] }

    /// What a formula in a line may take of it, in a chat of this width.
    static func room(_ width: CGFloat, measure: CGFloat, inset: CGFloat = 0) -> CGFloat {
        max(80, min(measure, width > 0 ? width : 375) - 2 * Measure.edge - inset)
    }
}

struct ChatBlockView: View, Equatable {
    let block: MarkdownBlock
    var said: String?
    var place: MarkdownPlace?
    /// Where it stands among the blocks of its answer (`ChatPiece`).
    let path: [Int]
    @Environment(\.chatInset) private var inset
    @Environment(\.chatLights) private var lights
    @Environment(ChatDrawingLook.self) private var look: ChatDrawingLook?
    @Environment(\.chatLooks) private var looks
    @ChatMetric private var text = ChatType.text

    nonisolated static func == (one: Self, other: Self) -> Bool {
        one.block == other.block && one.said == other.said && one.place == other.place && one.path == other.path
    }

    var body: some View {
        switch block {
        case .paragraph(let spans):
            ChatWritten(spans: spans) { words, drawn in
                words.text.chatFont(size: ChatType.text)
                    .lineSpacing(looks.leading)
                    .modifier(ChatMarkable(path: path, words: words.shown, drawn: words.drawn, links: words.links))
                    .fixedSize(horizontal: false, vertical: true)
                    .modifier(SaidBy(name: said, words: words.said, links: words.links, drawn: drawn))
                    .background { if words.isLit { ChatStepMark(step: ChatStepMark.words) } }
            }
        case .heading(let level, let spans):
            // The runs carry the font, so the heading's size and weight go into them.
            ChatWritten(spans: spans, size: ChatType.heading(level), weight: .semibold) { words, drawn in
                words.text.modifier(ChatMarkable(path: path, words: words.shown, drawn: words.drawn, links: words.links))
                    .fixedSize(horizontal: false, vertical: true)
                    .modifier(SaidBy(name: said, words: words.said, drawn: drawn))
                    .accessibilityAddTraits(.isHeader)
                    .background { if words.isLit { ChatStepMark(step: ChatStepMark.words) } }
            }
        case .code(let lang, let text, let open, let file):
            // Drawn once its fence is closed.
            switch look == nil || open ? "" : lang.lowercased() {
            case "mermaid": ChatDiagram(text: text, said: said, path: path)
            case "math": ChatFormula(text: text, written: nil, said: said, path: path)
            default: ChatCode(lang: lang, file: file, text: text, said: said, open: open, path: path)
            }
        case .formula(let text, let written):
            ChatFormula(text: text, written: written, said: said, path: path)
        case .quote(let blocks):
            HStack(alignment: .top, spacing: 10) {
                Capsule().fill(Ink.rule).frame(width: 3)
                ChatBlocks(blocks: blocks, said: said, places: place?.blocks ?? [], path: path)
                    .foregroundStyle(Ink.secondary)
                    .environment(\.chatInset, inset + 13).environment(\.chatInk, Ink.secondary)
            }
        case .callout(let kind, let blocks):
            ChatRemark(kind: kind, said: said) {
                ChatBlocks(blocks: blocks, places: place?.blocks ?? [], path: path).environment(\.chatInset, inset + 15.5)
            }
        case .folded(let title, let open, let blocks):
            ChatFolded(
                title: title, open: open, isLit: blocks.contains { $0.has(lights) }, said: said, path: path
            ) {
                ChatBlocks(blocks: blocks, places: place?.blocks ?? [], path: path + [1])
                    .environment(\.chatInset, inset + 22)
            }
        case .notes(let notes):
            ChatNotesFoot(notes: notes) { at in
                ChatBlocks(
                    blocks: notes[at].blocks,
                    places: place.flatMap { $0.items.indices.contains(at) ? $0.items[at].blocks : nil } ?? [],
                    path: path + [at])
                    .environment(\.chatInset, inset + 24)
            }
        case .list(let ordered, let start, let items):
            VStack(alignment: .leading, spacing: 6) {
                ForEach(items.indices, id: \.self) { index in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        let check = items[index].check
                        marker(ordered: ordered, number: start + index, of: start + items.count - 1, check: check)
                            .modifier(
                                SaidBy(
                                    name: index == 0 ? said : nil,
                                    words: check.map { String(localized: $0 ? "Done" : "Not done") }
                                        ?? (ordered ? "\(start + index)." : "•")))
                            // Over the ground of a line with a note.
                            .zIndex(1)
                        ChatBlocks(
                            blocks: items[index].blocks, places: place?.items[index].blocks ?? [], path: path + [index])
                            .environment(\.chatInset, inset + ChatType.mark * text / ChatType.text + 8)
                    }
                }
            }
        case .rule:
            Rectangle().fill(Ink.rule).frame(height: 1).padding(.vertical, 4)
        case .table(let align, let head, let rows):
            ChatTable(align: align, head: head, rows: rows, said: said, path: path)
        case .page(let page):
            ChatVisualBlock(page: page, said: said)
        case .pictures(let shown):
            ChatShownPictures(shown: shown, said: said)
        }
    }

    @ViewBuilder
    private func marker(ordered: Bool, number: Int, of last: Int, check: Bool?) -> some View {
        if let check {
            Image(systemName: check ? "checkmark.square.fill" : "square").chatFont(size: ChatType.line)
                .foregroundStyle(check ? Color.primary : Ink.secondary)
                .accessibilityLabel(check ? Text("Done") : Text("Not done"))
        } else if ordered {
            // As wide as the last, so that the words of all stand in line.
            Text(verbatim: "\(last).").chatFont(size: ChatType.text, digits: true).hidden()
                .overlay(alignment: .trailing) {
                    Text(verbatim: "\(number).").chatFont(size: ChatType.text, digits: true).fixedSize()
                }
                .foregroundStyle(Ink.secondary)
        } else {
            Text(verbatim: "•").chatFont(size: ChatType.text).foregroundStyle(Ink.secondary)
        }
    }
}

/// The words of a paragraph or a heading. They ask themselves for all that they are written by: what
/// holds them is equal by what was said alone (`ChatBlockView`), and SwiftUI takes a closure that
/// holds such a view for the one it had, whatever the text size or the words looked for are since.
struct ChatWritten<Shown: View>: View {
    let spans: [MarkdownSpan]
    var size = ChatType.text
    var weight = Font.Weight.regular
    @ViewBuilder let shown: (_ words: ChatSpans.Words, _ drawn: Bool) -> Shown
    @Environment(\.theme) private var theme
    @Environment(\.chatWidth) private var width
    @Environment(\.chatInset) private var inset
    @Environment(\.chatInk) private var ink
    @Environment(\.chatLights) private var lights
    @Environment(\.codeFiles) private var files
    @Environment(\.displayScale) private var scale
    @Environment(\.drawingShare) private var share
    @Environment(\.chatLooks) private var looks
    @ChatMetric private var text = ChatType.text
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    var body: some View {
        ChatFormulas(spans: spans) { formulas in
            shown(
                ChatSpans.words(
                    spans, theme: theme, size: size * text / ChatType.text, weight: weight, files: files, ink: ink,
                    formulas: formulas, room: ChatType.room(width, measure: measure, inset: inset), share: share,
                    scale: scale, lights: lights, looks: looks),
                !formulas.isEmpty)
        }
        .modifier(ChatNotePress(isOn: spans.contains(where: \.note)))
    }
}

extension EnvironmentValues {
    /// How far in from the column's edge the words of a quote or a list stand.
    @Entry var chatInset: CGFloat = 0
    /// How much smaller all that is drawn in an answer is than its words ask for.
    @Entry var drawingShare: CGFloat = 1
    /// The colour of its words, a quote's quieter.
    @Entry var chatInk: Color = .primary
    /// What is looked for in them, which lights up.
    @Entry var chatLights = ""
}

enum ChatSpans {
    /// `files`: what can be opened of what stands as code. `ink`: the colour
    /// of the words.
    static func attributed(
        _ spans: [MarkdownSpan], theme: Theme, size: CGFloat = ChatType.text, weight: Font.Weight = .regular,
        files: CodeFiles? = nil, ink: Color = .primary, looks: ChatLooks = ChatLooks()
    ) -> AttributedString {
        var result = AttributedString()
        for span in spans {
            var piece = AttributedString(span.text)
            // Raised and lowered words are smaller, as small ones are.
            let size = span.sub || span.sup || span.note ? size * 0.72 : span.small ? size * 0.85 : size
            var font: Font =
                span.code
                ? .system(size: size * 0.88 * looks.codeScale, weight: weight, design: .monospaced)
                : .system(size: size, weight: weight, design: looks.design)
            if span.sup || span.note { piece.baselineOffset = size * 0.42 }
            if span.sub { piece.baselineOffset = size * -0.16 }
            if span.bold { font = font.weight(weight == .regular ? .semibold : .bold) }
            if span.italic { font = font.italic() }
            piece.font = font
            if span.strike { piece.strikethroughStyle = .single }
            if span.under { piece.underlineStyle = .single }
            if span.mark { piece.backgroundColor = Ink.waiting.opacity(0.28) }
            if span.code { piece.backgroundColor = Color(rgb: theme.foreground).opacity(0.08) }
            if span.note, let link = span.link, let url = ChatNotes.url(String(link.dropFirst(2))) {
                piece.link = url
                piece.foregroundColor = Ink.working
                result += piece
                continue
            }
            if let link = span.link, !link.isEmpty, let url = ChatLink(link)?.url ?? ChatLink.outside(link) {
                piece.link = url
                piece.underlineStyle = .single
            } else if span.code, span.link == nil, let url = files?.file(span.text)?.url {
                // It looks as all code does: that a file has this name, only
                // the computer knows.
                piece.link = url
                piece.foregroundColor = ink
            }
            result += piece
        }
        return result
    }

    /// Words as they are shown and as they are said, and the links among them.
    struct Words {
        let text: Text
        let said: String
        let links: [(words: String, url: URL)]
        /// Character by character as they are shown, and what each formula that
        /// is drawn there as one was written as.
        var shown = ""
        var drawn = [String]()
        /// Some of them light up.
        var isLit = false
    }

    /// Stands for a formula that is drawn, where the words are counted.
    static let drawn: Character = "\u{FFFC}"

    /// The same with the formulas that are drawn among them, in the words'
    /// own colour and on their line, none wider than `room`, and all by
    /// `share` smaller. `lights`: what is looked for in them.
    @MainActor static func words(
        _ spans: [MarkdownSpan], theme: Theme, size: CGFloat, weight: Font.Weight = .regular,
        files: CodeFiles? = nil, ink: Color = .primary,
        formulas: [String: ChatDrawing], room: CGFloat, share: CGFloat = 1, scale: CGFloat, lights: String = "",
        looks: ChatLooks = ChatLooks()
    ) -> Words {
        guard !formulas.isEmpty else {
            let words = attributed(spans, theme: theme, size: size, weight: weight, files: files, ink: ink, looks: looks)
            let said = String(words.characters)
            return Words(
                text: Text(words.lit(lights)), said: said, links: links(words), shown: said, isLit: said.has(lights))
        }
        var parts = [Text]()
        var said = ""
        var shown = ""
        var drawings = [String]()
        var links = [(words: String, url: URL)]()
        for span in spans {
            if let formula = span.formula, let one = formulas[formula], let drawn = one.drawn,
                case let by = drawn.fit(size, room: room) * share,
                let picture = one.picture(by: by, scale: scale)
            {
                parts.append(Text(Image(uiImage: picture)).baselineOffset((drawn.base - drawn.size.height) * by))
                said += formula
                shown.append(Self.drawn)
                drawings.append(span.text)
            } else {
                let words = attributed([span], theme: theme, size: size, weight: weight, files: files, ink: ink, looks: looks)
                parts.append(Text(words.lit(lights)))
                said += String(words.characters)
                shown += String(words.characters)
                links += self.links(words)
            }
        }
        return Words(
            text: joined(parts), said: said, links: links, shown: shown, drawn: drawings, isLit: said.has(lights))
    }

    /// Texts one after another, as one. One made of very many at once shows
    /// none of them: they go into it in groups.
    private static func joined(_ parts: [Text]) -> Text {
        let most = 30
        guard parts.count <= most else {
            let groups = stride(from: 0, to: parts.count, by: most).map { parts[$0..<min($0 + most, parts.count)] }
            return joined(groups.map { joined(Array($0)) })
        }
        let none = LocalizedStringKey.StringInterpolation(literalCapacity: 0, interpolationCount: parts.count)
        return Text(LocalizedStringKey(stringInterpolation: parts.reduce(into: none) { $0.appendInterpolation($1) }))
    }

    /// The links among the words, in order.
    static func links(_ words: AttributedString) -> [(words: String, url: URL)] {
        words.runs[\.link].compactMap { url, range in url.map { (String(words[range].characters), $0) } }
    }

    /// The width of the longest word of a cell, at most 180 points; of a
    /// formula that is drawn, all of it.
    @MainActor static func longestWord(
        _ spans: [MarkdownSpan], size: CGFloat = 15, formulas: [String: ChatDrawing] = [:], share: CGFloat = 1
    ) -> CGFloat {
        let font = UIFont.systemFont(ofSize: size, weight: .regular)
        let drawn = spans.map { $0.formula.flatMap { formulas[$0]?.drawn } }
        let words = zip(spans, drawn).flatMap { $1 == nil ? $0.text.split(whereSeparator: \.isWhitespace) : [] }
        let widest = words.map { (String($0) as NSString).size(withAttributes: [.font: font]).width }.max() ?? 0
        let wide = drawn.compactMap(\.self).map { $0.size.width * $0.fit(size, room: widestFormula) * share }
        return max(min(180, ceil(widest) + 1), ceil(wide.max() ?? 0))
    }

    /// The widest a formula in a table is.
    static let widestFormula: CGFloat = 420
}

/// A table: no column narrower than its longest word (at most 180), the
/// table alone moves sideways, and a word is never broken inside a cell.
struct ChatTable: View {
    let align: [String]
    let head: [[MarkdownSpan]]
    let rows: [[[MarkdownSpan]]]
    var said: String?
    var path = [Int]()
    @Environment(\.chatMarks) private var marks
    @Environment(\.theme) private var theme
    @Environment(\.chatInk) private var ink
    @Environment(\.chatLights) private var lights
    @Environment(\.codeFiles) private var files
    @Environment(\.displayScale) private var scale
    @Environment(\.drawingShare) private var share
    @Environment(\.chatLooks) private var looks
    @ChatMetric private var cell: CGFloat = 15

    private func alignment(_ column: Int) -> Alignment {
        switch align.indices.contains(column) ? align[column] : "none" {
        case "center": .center
        case "right": .trailing
        default: .leading
        }
    }

    private func widths(_ formulas: [String: ChatDrawing]) -> [CGFloat] {
        Self.widths(head: head, rows: rows, size: cell, formulas: formulas, share: share)
    }

    private static func widths(
        head: [[MarkdownSpan]], rows: [[[MarkdownSpan]]], size: CGFloat, formulas: [String: ChatDrawing] = [:],
        share: CGFloat = 1
    ) -> [CGFloat] {
        head.indices.map { column in
            ([head[column]] + rows.map { $0.indices.contains(column) ? $0[column] : [] })
                .map { ChatSpans.longestWord($0, size: size, formulas: formulas, share: share) }.max() ?? 40
        }
    }

    /// How wide it is at the least: anything narrower moves it sideways.
    static func least(head: [[MarkdownSpan]], rows: [[[MarkdownSpan]]], size: CGFloat) -> CGFloat {
        widths(head: head, rows: rows, size: size).reduce(0, +) + between * CGFloat(max(0, head.count - 1))
    }

    private static let between: CGFloat = 16

    private func words(
        _ spans: [MarkdownSpan], weight: Font.Weight = .regular, _ formulas: [String: ChatDrawing]
    ) -> ChatSpans.Words {
        ChatSpans.words(
            spans, theme: theme, size: cell, weight: weight, files: files, ink: ink, formulas: formulas,
            room: ChatSpans.widestFormula, share: share, scale: scale, lights: lights, looks: looks)
    }

    var body: some View {
        let spans = (head + rows.joined()).flatMap(\.self)
        ChatFormulas(spans: spans) { table($0) }.modifier(ChatNotePress(isOn: spans.contains(where: \.note)))
    }

    private func table(_ formulas: [String: ChatDrawing]) -> some View {
        let widths = widths(formulas)
        return ChatTablePlace {
            grid(formulas, widths)
            ChatTableCopy { ChatTableCopies(align: align, head: head, rows: rows) }
        }
    }

    private func grid(_ formulas: [String: ChatDrawing], _ widths: [CGFloat]) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            Grid(alignment: .leading, horizontalSpacing: Self.between, verticalSpacing: 8) {
                GridRow {
                    ForEach(head.indices, id: \.self) { column in
                        let words = words(head[column], weight: .semibold, formulas)
                        let named = SaidBy(name: column == 0 ? said : nil, words: words.said, drawn: !formulas.isEmpty)
                        words.text
                            .modifier(ChatMarkable(path: path + [0, column], words: words.shown, drawn: words.drawn, links: words.links))
                            .modifier(named)
                            .frame(minWidth: widths[column], alignment: alignment(column))
                            // The whole column stands on its side: a figure under its head's end.
                            .gridColumnAlignment(alignment(column).horizontal)
                    }
                }
                Divider()
                ForEach(rows.indices, id: \.self) { row in
                    GridRow {
                        ForEach(head.indices, id: \.self) { column in
                            let words = words(rows[row][column], formulas)
                            words.text
                                .modifier(
                                    ChatMarkable(path: path + [row + 1, column], words: words.shown, drawn: words.drawn, links: words.links))
                                .modifier(SaidBy(name: nil, words: words.said, drawn: !formulas.isEmpty))
                                .frame(minWidth: widths[column], alignment: alignment(column))
                                .background { if words.isLit { ChatStepMark(step: ChatStepMark.words) } }
                        }
                    }
                }
            }
            .padding(.vertical, 4)
        }
        .onScrollGeometryChange(for: CGFloat.self, of: \.contentOffset.x) { _, _ in marks?.list?.changed() }
    }
}

extension MarkdownBlock {
    var isHeading: Bool {
        if case .heading = self { true } else { false }
    }

    /// It is made of others: a quote, a remark, a part that folds, a list or the notes.
    var holdsBlocks: Bool {
        switch self {
        case .quote, .list, .callout, .folded, .notes: true
        default: false
        }
    }

    /// What of it is drawn, place by place.
    fileprivate var drawings: [(what: ChatDrawing.What, text: String)] {
        switch self {
        case .paragraph(let spans), .heading(_, let spans): spans.compactMap(\.drawing)
        case .table(_, let head, let rows): (head + rows.joined()).flatMap { $0.compactMap(\.drawing) }
        case .formula(let text, _): [(.block, text)]
        case .code(let lang, let text, false, _):
            switch lang.lowercased() {
            case "mermaid": [(.diagram, text)]
            case "math": [(.block, text)]
            default: []
            }
        case .folded(let title, _, let blocks): title.compactMap(\.drawing) + blocks.flatMap(\.drawings)
        case .quote, .callout, .list, .notes: inside.flatMap(\.block.drawings)
        case .code, .rule, .page, .pictures: []
        }
    }
}

extension MarkdownSpan {
    fileprivate var drawing: (what: ChatDrawing.What, text: String)? { formula.map { (.line, $0) } }
}

/// Who said it, said before the words to VoiceOver, as Messages does. Words
/// with a label of their own hide their links: those are actions then.
struct SaidBy: ViewModifier {
    let name: String?
    let words: String
    var links: [(words: String, url: URL)] = []
    /// A formula among them is drawn: it is said by what it says.
    var drawn = false
    @Environment(\.openURL) private var openURL

    func body(content: Content) -> some View {
        if name != nil || drawn {
            content.accessibilityLabel(name.map { Text("\($0) said, \(words)") } ?? Text(verbatim: words))
                .accessibilityActions {
                    ForEach(links.indices, id: \.self) { n in
                        Button {
                            openURL(links[n].url)
                        } label: {
                            Text("Open \(links[n].words)")
                        }
                    }
                }
        } else {
            content
        }
    }
}
