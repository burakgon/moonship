import MoonshipBridge
import SwiftUI

/// A chat's Markdown as blocks: the shared subset, drawn by the app.
struct ChatMarkdownView: View {
    let blocks: [MarkdownBlock]
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            ForEach(blocks.indices, id: \.self) { index in
                ChatBlockView(block: blocks[index])
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The fonts of a chat on a phone: text 16/24, code 13.
enum ChatType {
    static let text: CGFloat = 16
    static let leading: CGFloat = 8
    static let code: CGFloat = 13
}

struct ChatBlockView: View {
    let block: MarkdownBlock
    @Environment(\.theme) private var theme

    var body: some View {
        switch block {
        case .paragraph(let spans):
            Text(ChatSpans.attributed(spans, theme: theme)).font(.system(size: ChatType.text))
                .lineSpacing(ChatType.leading).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        case .heading(let level, let spans):
            Text(ChatSpans.attributed(spans, theme: theme))
                .font(.system(size: [22, 19, 17, 16, 16, 16][min(5, max(0, level - 1))], weight: .semibold))
                .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
        case .code(let lang, let text):
            ChatCode(lang: lang, text: text)
        case .quote(let blocks):
            HStack(alignment: .top, spacing: 10) {
                Capsule().fill(Ink.rule).frame(width: 3)
                ChatMarkdownView(blocks: blocks).foregroundStyle(Ink.secondary)
            }
        case .list(let ordered, let start, let items):
            VStack(alignment: .leading, spacing: 6) {
                ForEach(items.indices, id: \.self) { index in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        marker(ordered: ordered, number: start + index, check: items[index].check)
                        ChatMarkdownView(blocks: items[index].blocks)
                    }
                }
            }
        case .rule:
            Rectangle().fill(Ink.rule).frame(height: 1).padding(.vertical, 4)
        case .table(let align, let head, let rows):
            ChatTable(align: align, head: head, rows: rows)
        }
    }

    @ViewBuilder
    private func marker(ordered: Bool, number: Int, check: Bool?) -> some View {
        if let check {
            Image(systemName: check ? "checkmark.square.fill" : "square").font(.system(size: 15))
                .foregroundStyle(check ? Color.primary : Ink.secondary)
                .accessibilityLabel(check ? Text("Done") : Text("Not done"))
        } else if ordered {
            Text(verbatim: "\(number).").font(.system(size: ChatType.text).monospacedDigit())
                .foregroundStyle(Ink.secondary)
        } else {
            Text(verbatim: "•").font(.system(size: ChatType.text)).foregroundStyle(Ink.secondary)
        }
    }
}

enum ChatSpans {
    static func attributed(_ spans: [MarkdownSpan], theme: Theme, size: CGFloat = ChatType.text) -> AttributedString {
        var result = AttributedString()
        for span in spans {
            var piece = AttributedString(span.text)
            var font: Font = span.code ? .system(size: size - 2, design: .monospaced) : .system(size: size)
            if span.bold { font = font.weight(.semibold) }
            if span.italic { font = font.italic() }
            piece.font = font
            if span.strike { piece.strikethroughStyle = .single }
            if span.code { piece.backgroundColor = Color(rgb: theme.foreground).opacity(0.08) }
            if let link = span.link, !link.isEmpty, let url = URL(string: link) {
                piece.link = url
                piece.underlineStyle = .single
            }
            result += piece
        }
        return result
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
            if !lang.isEmpty {
                Text(verbatim: Self.name(lang)).font(.caption.weight(.medium)).foregroundStyle(Ink.secondary)
            }
            ScrollView(.horizontal, showsIndicators: false) {
                Text(verbatim: text).font(.system(size: ChatType.code, design: .monospaced))
                    .lineSpacing(6).fixedSize().textSelection(.enabled)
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
    @Environment(\.theme) private var theme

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
                .map { ChatSpans.longestWord($0) }.max() ?? 40
        }
    }

    var body: some View {
        let widths = widths
        ScrollView(.horizontal, showsIndicators: false) {
            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 8) {
                GridRow {
                    ForEach(head.indices, id: \.self) { column in
                        Text(ChatSpans.attributed(head[column], theme: theme, size: 15)).fontWeight(.semibold)
                            .frame(minWidth: widths[column], alignment: alignment(column))
                    }
                }
                Divider()
                ForEach(rows.indices, id: \.self) { row in
                    GridRow {
                        ForEach(head.indices, id: \.self) { column in
                            Text(ChatSpans.attributed(rows[row][column], theme: theme, size: 15))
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
