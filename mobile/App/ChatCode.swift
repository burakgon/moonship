import MoonshipBridge
import SwiftUI

/// Fenced code: the file its fence names, else its language, and Copy over its lines. A line
/// longer than the column goes on in the next, a little further in, as on the window.
struct ChatCode: View {
    let lang: String
    /// What its fence names, "" where that is none.
    var file = ""
    let text: String
    var said: String?
    /// What it is the text of, where it can be drawn.
    var drawing: ChatDrawing?
    /// Its fence is still to close.
    var open = false
    var path = [Int]()
    @Environment(\.codeFiles) private var files
    @Environment(\.chatRow) private var row
    @Environment(\.chatPath) private var outer
    @Environment(VisualPages.self) private var visuals: VisualPages?
    @Environment(ChatDrawingLook.self) private var look: ChatDrawingLook?
    @Environment(\.chatLights) private var lights
    @Environment(\.openURL) private var opens
    @Environment(\.chatLooks) private var looks
    @Environment(\.chatMarks) private var marks
    @Environment(\.isMeasured) private var isMeasured
    @State private var place = ChatHeadPlace()
    @ChatMetric private var size = ChatType.code

    static func name(_ lang: String) -> String {
        let names: [String: String] = [
            "rust": "Rust", "rs": "Rust", "ts": "TypeScript", "typescript": "TypeScript", "tsx": "TypeScript",
            "js": "JavaScript", "javascript": "JavaScript", "jsx": "JavaScript", "sh": "Shell", "bash": "Shell",
            "zsh": "Shell", "shell": "Shell", "console": "Shell", "swift": "Swift", "py": "Python",
            "python": "Python", "go": "Go", "json": "JSON", "yaml": "YAML", "yml": "YAML", "toml": "TOML",
            "md": "Markdown", "markdown": "Markdown", "html": "HTML", "css": "CSS", "c": "C", "cpp": "C++",
            "c++": "C++", "kotlin": "Kotlin", "kt": "Kotlin", "java": "Java", "ruby": "Ruby", "rb": "Ruby",
            "sql": "SQL", "diff": "Diff", "patch": "Diff",
        ]
        return names[lang.lowercased()] ?? lang
    }

    /// Its language as the fence says it, else as the file's name ends.
    static func kind(_ lang: String, file: String) -> String {
        guard !file.isEmpty, lang.isEmpty || lang.contains(where: { ":/.=".contains($0) }) else { return lang }
        return file.split(separator: "/").last.flatMap { $0.contains(".") ? $0.split(separator: ".").last : nil }.map(String.init) ?? ""
    }

    /// Whether code is a page of its own, from its first word on: a part of one is nothing to look at by itself.
    static func isPage(_ lang: String, _ text: String) -> Bool {
        guard ["html", "htm", "xhtml"].contains(lang.lowercased()) else { return false }
        let start = text.drop(while: \.isWhitespace).prefix(14).lowercased()
        return start == "<!doctype html" || start.hasPrefix("<html")
    }

    private var kind: String { Self.name(Self.kind(lang, file: file)) }

    /// How much further in what a line goes on with stands: two letters.
    private var further: CGFloat { size * looks.codeScale * 1.2 }

    var body: some View {
        // Whether the page is shown that this is the code of.
        let page = !open && visuals != nil && Self.isPage(Self.kind(lang, file: file), text)
            ? look?.fold(row, outer + path, false) : nil
        let _ = page.map { ChatDrawings.shared.note($0) }
        // Its lines go on otherwise than all code does.
        let turned = open ? nil : look?.fold(row, outer + path + [-1], false)
        let _ = turned.map { ChatDrawings.shared.note($0) }
        let wraps = looks.wrap != (turned?.isOpen ?? false)
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 0) {
                if !file.isEmpty {
                    named.font(.caption.weight(.medium)).lineLimit(1).truncationMode(.head)
                        .modifier(SaidBy(name: said, words: file))
                }
                if !kind.isEmpty {
                    Text(verbatim: kind).font(.caption.weight(.medium))
                        .foregroundStyle(file.isEmpty ? Ink.secondary : Ink.tertiary)
                        .modifier(SaidBy(name: file.isEmpty ? said : nil, words: kind))
                        .padding(.leading, file.isEmpty ? 0 : 8).fixedSize().layoutPriority(1)
                }
                Spacer(minLength: 8)
                Group {
                    if let drawing, drawing.drawn != nil {
                        ChatDrawingButton(name: Text("Show Diagram"), symbol: "photo") { drawing.asText = false }
                    }
                    if let page {
                        ChatDrawingButton(
                            name: page.isOpen ? Text("Show Source") : Text("Show Preview"),
                            symbol: page.isOpen ? "chevron.left.forwardslash.chevron.right" : "eye"
                        ) { page.isOpen.toggle() }
                        .accessibilityIdentifier("chat-code-preview")
                    }
                    if let turned, page?.isOpen != true {
                        ChatDrawingButton(
                            name: wraps ? Text("Don’t Wrap Lines") : Text("Wrap Lines"),
                            symbol: wraps ? "arrow.left.and.right" : "arrow.turn.down.left"
                        ) { turned.isOpen.toggle() }
                        .accessibilityIdentifier("chat-code-wrap")
                    }
                    ChatCopyButton(name: "Copy Code", words: text).padding(.trailing, -14)
                }
                .padding(.vertical, -14).layoutPriority(1)
            }
            .modifier(ChatHeadStays(place: place)).zIndex(1)
            if let page, page.isOpen, let visuals {
                ChatCodePage(text: text, visuals: visuals)
            } else if wraps {
                lines
            } else {
                ScrollView(.horizontal, showsIndicators: false) { aside }
                    .onScrollGeometryChange(for: CGFloat.self, of: \.contentOffset.x) { _, _ in marks?.list?.changed() }
            }
            if let why = drawing?.why { ChatNotDrawn(why: why, one: drawing) }
        }
        .padding(12)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .background { if !isMeasured { ChatHeadMark(place: place) } }
        // A diagram has a mark of its own around it.
        .background { if page != nil || turned != nil && drawing == nil { ChatDrawingMark() } }
    }

    private var lines: some View {
        written(further: further)
            .fixedSize(horizontal: false, vertical: true)
            .modifier(SaidBy(name: lang.isEmpty && file.isEmpty ? said : nil, words: text))
            .background { if text.has(lights) { ChatStepMark(step: ChatStepMark.words) } }
            .padding(.trailing, further)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// Its lines as they were written, each on one of its own however long.
    private var aside: some View {
        written(further: 0)
            .fixedSize()
            .modifier(SaidBy(name: lang.isEmpty && file.isEmpty ? said : nil, words: text))
            .background { if text.has(lights) { ChatStepMark(step: ChatStepMark.words) } }
    }

    /// A text that is higher than a layer can be draws nothing at all: a long one stands there in parts, one under
    /// another as its lines do, and is marked as the one it is.
    @ViewBuilder private func written(further: CGFloat) -> some View {
        let all = CodeInk.words(text, lang: Self.kind(lang, file: file)).lit(lights)
        let parts = Self.parts(of: all)
        if parts.count < 2 {
            styled(all, further).modifier(ChatMarkable(path: path, words: text, further: further))
        } else {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(parts.indices, id: \.self) { styled(parts[$0], further).fixedSize(horizontal: false, vertical: true) }
            }
            .modifier(ChatMarkable(path: path, words: text, further: further, whole: AnyView(styled(all, further))))
        }
    }

    private func styled(_ words: AttributedString, _ further: CGFloat) -> some View {
        Text(words).chatFont(size: ChatType.code, design: .monospaced).lineSpacing(4).textRenderer(GoesOnFurther(by: further))
    }

    /// Cut at the ends of lines, each part of so few that it can be drawn, also in large letters and a narrow column.
    static func parts(of all: AttributedString, lines most: Int = 50, letters: Int = 900) -> [AttributedString] {
        let words = all.characters
        var (found, from, at, lines, count) = ([AttributedString](), words.startIndex, words.startIndex, 0, 0)
        while at < words.endIndex {
            let next = words.index(after: at)
            count += 1
            if words[at].isNewline { lines += 1 }
            if words[at].isNewline, lines >= most || count >= letters, next < words.endIndex {
                // The line's end is where the next part begins.
                found.append(AttributedString(all[from..<at]))
                (from, lines, count) = (next, 0, 0)
            }
            at = next
        }
        return found + [AttributedString(all[from...])]
    }

    /// The file's name, which opens it where it is one of the project's.
    @ViewBuilder private var named: some View {
        if let url = files?.file(file)?.url {
            Button {
                opens(url)
            } label: {
                Text(verbatim: file).padding(.vertical, 14).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.vertical, -14)
        } else {
            Text(verbatim: file)
        }
    }
}

/// Draws what a line goes on with, where the column ends, further in than where the line began. It asks for no
/// `displayPadding`: a text is drawn as much wider as that is than it was measured, so more went into a line, and what
/// was measured for the lines that were not needed stood empty under them. Nothing is cut off without it.
struct GoesOnFurther: TextRenderer {
    let by: CGFloat

    func draw(layout: Text.Layout, in context: inout GraphicsContext) {
        for line in layout {
            guard line.goesOn else {
                context.draw(line)
                continue
            }
            var further = context
            further.translateBy(x: by, y: 0)
            further.draw(line)
        }
    }
}

extension Text.Layout.CharacterIndex {
    /// The number of a character in its paragraph, in UTF-16. The type has nothing
    /// else in it, and gives only how far one is from another.
    var number: Int { unsafeBitCast(self, to: Int.self) }
}

extension Text.Layout.Line {
    /// The first character it has of its paragraph; nil for one of no letters.
    var first: Int? { lazy.flatMap { [$0.characterIndices.first, $0.characterIndices.last] }.compactMap { $0?.number }.min() }
    /// Its paragraph began in a line before it.
    var goesOn: Bool { first ?? 0 > 0 }
}

/// Code in its colours, read once for each text.
enum CodeInk {
    @MainActor private static let known = NSCache<NSString, Words>()
    private final class Words {
        let words: AttributedString
        init(_ words: AttributedString) { self.words = words }
    }

    static func color(_ tone: CodeTone) -> Color {
        switch tone {
        case .word: Ink.codeWord
        case .text: Ink.codeText
        case .comment: Ink.secondary
        case .number: Ink.codeNumber
        case .type: Ink.codeType
        }
    }

    /// A command, in the colours of the shell, and each script that stands in it in those of its own language.
    @MainActor static func command(_ text: String) -> AttributedString {
        let scripts = ScriptWithin.all(in: text)
        guard !scripts.isEmpty else { return words(text, lang: "sh") }
        let key = ("command\u{0}" + text) as NSString
        if let known = known.object(forKey: key) { return known.words }
        var all = words(text, lang: "sh")
        for script in scripts.reversed() {
            let range = NSRange(location: script.at.lowerBound, length: script.at.count)
            guard let place = Range(range, in: all), let part = Range(range, in: text) else { continue }
            all.replaceSubrange(place, with: words(String(text[part]), lang: script.ending))
        }
        known.countLimit = 200
        known.setObject(Words(all), forKey: key)
        return all
    }

    @MainActor static func words(_ text: String, lang: String) -> AttributedString {
        guard let reader = CodeWords(lang) else { return AttributedString(text) }
        let key = (lang + "\u{0}" + text) as NSString
        if let known = known.object(forKey: key) { return known.words }
        var words = AttributedString()
        let bytes = text.utf8
        var (at, index) = (0, text.startIndex)
        func take(to end: Int, _ tone: CodeTone?) {
            guard end > at else { return }
            let next = bytes.index(index, offsetBy: end - at)
            var piece = AttributedString(text[index..<next])
            if let tone { piece.foregroundColor = color(tone) }
            words += piece
            (at, index) = (end, next)
        }
        for run in reader.runs(text) {
            take(to: run.range.lowerBound, nil)
            take(to: run.range.upperBound, run.tone)
        }
        take(to: bytes.count, nil)
        known.countLimit = 200
        known.setObject(Words(words), forKey: key)
        return words
    }
}

/// A table with its Copy under its own right end, or the column's where it is wider.
struct ChatTablePlace: Layout {
    /// The table and its Copy as they are for a width: it is asked for them several times over.
    struct Measured {
        var own: CGFloat?
        var sizes = [CGFloat: [CGSize]]()
    }

    func makeCache(subviews: Subviews) -> Measured { Measured() }

    private func width(_ room: CGFloat?, _ subviews: Subviews, _ cache: inout Measured) -> CGFloat {
        let own = cache.own ?? subviews.map { $0.sizeThatFits(.unspecified).width }.max() ?? 0
        cache.own = own
        return min(own, room ?? .infinity)
    }

    private func sizes(_ width: CGFloat, _ subviews: Subviews, _ cache: inout Measured) -> [CGSize] {
        if let known = cache.sizes[width] { return known }
        let sizes = subviews.map { $0.sizeThatFits(.init(width: width, height: nil)) }
        cache.sizes[width] = sizes
        return sizes
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout Measured) -> CGSize {
        let width = width(proposal.width, subviews, &cache)
        return CGSize(width: width, height: sizes(width, subviews, &cache).map(\.height).reduce(0, +))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Measured) {
        var top = bounds.minY
        for (at, size) in sizes(bounds.width, subviews, &cache).enumerated() {
            let left = at == 0 ? bounds.minX : bounds.maxX - size.width
            subviews[at].place(
                at: CGPoint(x: left, y: top), proposal: .init(width: at == 0 ? bounds.width : size.width, height: size.height))
            top += size.height
        }
    }
}

/// Copies all of a table: words for a message, a file of values, or the cells of a spreadsheet.
struct ChatTableCopy: View {
    let copies: () -> ChatTableCopies
    @State private var times = 0
    @State private var done = false

    var body: some View {
        Menu {
            Button("Copy as Markdown") { copy(\.markdown) }.accessibilityIdentifier("table-copy-markdown")
            Button("Copy as CSV") { copy(\.csv) }.accessibilityIdentifier("table-copy-csv")
            Button("Copy for a Spreadsheet") { copy(\.cells) }.accessibilityIdentifier("table-copy-cells")
        } label: {
            HStack(spacing: 6) {
                Image(systemName: done ? "checkmark" : "doc.on.doc").contentTransition(.symbolEffect(.replace))
                done ? Text("Copied") : Text("Copy")
            }
            .chatFont(size: 13.5, weight: .medium)
            .foregroundStyle(done ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary))
            .frame(minWidth: 44, minHeight: 44, alignment: .trailing).contentShape(.rect)
        }
        .buttonStyle(.plain).fixedSize()
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.vertical, -8)
        .accessibilityLabel(done ? Text("Copied") : Text("Copy Table"))
        .accessibilityIdentifier("chat-copy-table")
        .sensoryFeedback(.success, trigger: times)
        .task(id: times) {
            guard done else { return }
            try? await Task.sleep(for: .seconds(1.6))
            if !Task.isCancelled { done = false }
        }
    }

    private func copy(_ kind: KeyPath<ChatTableCopies, String>) {
        UIPasteboard.general.string = copies()[keyPath: kind]
        done = true
        times += 1
    }
}
