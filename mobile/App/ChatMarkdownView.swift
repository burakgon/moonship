import MoonshipBridge
import SwiftUI

/// A chat's Markdown as blocks: the shared subset, drawn by the app.
struct ChatMarkdownView: View {
    let blocks: [MarkdownBlock]
    /// Who said it, for VoiceOver at its first words: "Claude Code said, …".
    var said: String?
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            ForEach(blocks.indices, id: \.self) { index in
                ChatBlockView(block: blocks[index], said: index == 0 ? said : nil)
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

    init(size: CGFloat, weight: Font.Weight, design: Font.Design, digits: Bool) {
        _size = ScaledMetric(wrappedValue: size, relativeTo: .body)
        self.weight = weight
        self.design = design
        self.digits = digits
    }

    func body(content: Content) -> some View {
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

/// The fonts of a chat on a phone: text 16/24, code 13, at the standard size.
enum ChatType {
    static let text: CGFloat = 16
    static let leading: CGFloat = 8
    static let code: CGFloat = 13
    /// The reading column at the standard text size: lines of about seventy
    /// characters, centred on a wide screen. It grows with the text.
    static let measure: CGFloat = 600
}

struct ChatBlockView: View {
    let block: MarkdownBlock
    var said: String?
    @Environment(\.theme) private var theme
    @ScaledMetric(relativeTo: .body) private var text = ChatType.text

    var body: some View {
        switch block {
        case .paragraph(let spans):
            let words = ChatSpans.attributed(spans, theme: theme, size: text)
            Text(words).chatFont(size: ChatType.text)
                .lineSpacing(ChatType.leading).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .modifier(SaidBy(name: said, words: String(words.characters), links: ChatSpans.links(words)))
        case .heading(let level, let spans):
            // The runs carry the font, so the heading's size and weight go into them.
            Text(
                ChatSpans.attributed(
                    spans, theme: theme,
                    size: [22, 19, 17, 16, 16, 16][min(5, max(0, level - 1))] * text / ChatType.text,
                    weight: .semibold)
            )
            .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            .modifier(
                SaidBy(name: said, words: String(ChatSpans.attributed(spans, theme: theme, size: text).characters))
            )
            .accessibilityAddTraits(.isHeader)
        case .code(let lang, let text):
            ChatCode(lang: lang, text: text, said: said)
        case .quote(let blocks):
            HStack(alignment: .top, spacing: 10) {
                Capsule().fill(Ink.rule).frame(width: 3)
                ChatMarkdownView(blocks: blocks, said: said).foregroundStyle(Ink.secondary)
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
                        ChatMarkdownView(blocks: items[index].blocks)
                    }
                }
            }
        case .rule:
            Rectangle().fill(Ink.rule).frame(height: 1).padding(.vertical, 4)
        case .table(let align, let head, let rows):
            ChatTable(align: align, head: head, rows: rows, said: said)
        }
    }

    @ViewBuilder
    private func marker(ordered: Bool, number: Int, of last: Int, check: Bool?) -> some View {
        if let check {
            Image(systemName: check ? "checkmark.square.fill" : "square").chatFont(size: 15)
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

enum ChatSpans {
    static func attributed(
        _ spans: [MarkdownSpan], theme: Theme, size: CGFloat = ChatType.text, weight: Font.Weight = .regular
    ) -> AttributedString {
        var result = AttributedString()
        for span in spans {
            var piece = AttributedString(span.text)
            var font: Font =
                span.code
                ? .system(size: size * 0.88, weight: weight, design: .monospaced) : .system(size: size, weight: weight)
            if span.bold { font = font.weight(weight == .regular ? .semibold : .bold) }
            if span.italic { font = font.italic() }
            piece.font = font
            if span.strike { piece.strikethroughStyle = .single }
            if span.code { piece.backgroundColor = Color(rgb: theme.foreground).opacity(0.08) }
            if let link = span.link, !link.isEmpty, let url = ChatLink(link)?.url ?? URL(string: link) {
                piece.link = url
                piece.underlineStyle = .single
            }
            result += piece
        }
        return result
    }

    /// The links among the words, in order.
    static func links(_ words: AttributedString) -> [(words: String, url: URL)] {
        words.runs[\.link].compactMap { url, range in url.map { (String(words[range].characters), $0) } }
    }

    /// The width of the longest word of a cell, at most 180 points.
    static func longestWord(_ spans: [MarkdownSpan], size: CGFloat = 15) -> CGFloat {
        let font = UIFont.systemFont(ofSize: size, weight: .regular)
        let words = spans.flatMap { $0.text.split(whereSeparator: \.isWhitespace) }
        let widest = words.map { (String($0) as NSString).size(withAttributes: [.font: font]).width }.max() ?? 0
        return min(180, ceil(widest) + 1)
    }
}

/// Fenced code: its language by name, moving sideways, never wrapped.
struct ChatCode: View {
    let lang: String
    let text: String
    var said: String?
    @Environment(\.theme) private var theme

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

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 0) {
                if !lang.isEmpty {
                    Text(verbatim: Self.name(lang)).font(.caption.weight(.medium)).foregroundStyle(Ink.secondary)
                        .modifier(SaidBy(name: said, words: Self.name(lang)))
                }
                Spacer(minLength: 0)
                ChatCopyButton(name: "Copy code", words: text).padding(.vertical, -14).padding(.trailing, -14)
            }
            ScrollView(.horizontal, showsIndicators: false) {
                Text(verbatim: text).chatFont(size: ChatType.code, design: .monospaced)
                    .lineSpacing(6).fixedSize().textSelection(.enabled)
                    .modifier(SaidBy(name: lang.isEmpty ? said : nil, words: text))
            }
        }
        .padding(12)
        .background(Color(rgb: theme.foreground).opacity(0.06), in: .rect(cornerRadius: 12))
    }
}

/// A table: no column narrower than its longest word (at most 180), the
/// table alone moves sideways, and a word is never broken inside a cell.
struct ChatTable: View {
    let align: [String]
    let head: [[MarkdownSpan]]
    let rows: [[[MarkdownSpan]]]
    var said: String?
    @Environment(\.theme) private var theme
    @ScaledMetric(relativeTo: .body) private var cell: CGFloat = 15

    private func alignment(_ column: Int) -> Alignment {
        switch align.indices.contains(column) ? align[column] : "none" {
        case "center": .center
        case "right": .trailing
        default: .leading
        }
    }

    private var widths: [CGFloat] {
        head.indices.map { column in
            ([head[column]] + rows.map { $0.indices.contains(column) ? $0[column] : [] })
                .map { ChatSpans.longestWord($0, size: cell) }.max() ?? 40
        }
    }

    var body: some View {
        let widths = widths
        ScrollView(.horizontal, showsIndicators: false) {
            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 8) {
                GridRow {
                    ForEach(head.indices, id: \.self) { column in
                        let words = ChatSpans.attributed(head[column], theme: theme, size: cell, weight: .semibold)
                        Text(words)
                            .modifier(SaidBy(name: column == 0 ? said : nil, words: String(words.characters)))
                            .frame(minWidth: widths[column], alignment: alignment(column))
                    }
                }
                Divider()
                ForEach(rows.indices, id: \.self) { row in
                    GridRow {
                        ForEach(head.indices, id: \.self) { column in
                            Text(ChatSpans.attributed(rows[row][column], theme: theme, size: cell))
                                .frame(minWidth: widths[column], alignment: alignment(column))
                        }
                    }
                }
            }
            .textSelection(.enabled)
            .padding(.vertical, 4)
        }
    }
}

/// Who said it, said before the words to VoiceOver, as Messages does. Words
/// with a label of their own hide their links: those are actions then.
struct SaidBy: ViewModifier {
    let name: String?
    let words: String
    var links: [(words: String, url: URL)] = []
    @Environment(\.openURL) private var openURL

    func body(content: Content) -> some View {
        if let name {
            content.accessibilityLabel(Text("\(name) said, \(words)"))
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
