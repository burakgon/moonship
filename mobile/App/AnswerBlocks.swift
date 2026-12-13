import SwiftUI

/// A terminal helper may return arbitrary text. Preserve unfinished code
/// fences and limit parsing work for machine-generated logs.
enum AnswerBlock: Equatable, Sendable {
    case paragraph(AttributedString)
    case title(AttributedString, Int)
    case quote(AttributedString)
    case code(language: String, source: String)
    case divider
    case table(AnswerTable)

    static func inline(_ text: String) -> AttributedString {
        let options = AttributedString.MarkdownParsingOptions(
            interpretedSyntax: .inlineOnlyPreservingWhitespace,
            failurePolicy: .returnPartiallyParsedIfPossible)
        guard text.utf8.count <= 24_576, var result = try? AttributedString(markdown: text, options: options) else {
            return AttributedString(text)
        }
        // A helper can never invoke a custom scheme or a local file reader.
        let blocked = result.runs.compactMap { run -> Range<AttributedString.Index>? in
            guard let link = run.link else { return nil }
            guard let scheme = link.scheme?.lowercased(), ["http", "https"].contains(scheme),
                link.host != nil, link.user == nil, link.password == nil
            else { return run.range }
            return nil
        }
        for range in blocked { result[range].link = nil }
        return result
    }

    @concurrent static func format(_ text: String) async -> [Self] {
        guard text.utf8.count <= 192 * 1024 else { return [.paragraph(AttributedString(text))] }
        let lines = text.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
        var parts = [Self]()
        var paragraph = [Substring]()
        var quoted = [Substring]()
        var source = [Substring]()
        var fence = ""
        var language = ""
        func flush() {
            if !paragraph.isEmpty {
                parts.append(.paragraph(inline(paragraph.joined(separator: "\n"))))
                paragraph.removeAll(keepingCapacity: true)
            }
            if !quoted.isEmpty {
                parts.append(.quote(inline(quoted.joined(separator: "\n"))))
                quoted.removeAll(keepingCapacity: true)
            }
        }
        func endCode() {
            parts.append(.code(language: language, source: source.joined(separator: "\n")))
            source.removeAll(keepingCapacity: true)
            fence = ""
        }
        var skipTo = 0
        var cellsLeft = 512
        for (index, line) in lines.enumerated() where index >= skipTo {
            if Task.isCancelled { return [] }
            guard parts.count < 512 else { return [.paragraph(AttributedString(text))] }
            let left = line.drop(while: { $0 == " " })
            if !fence.isEmpty {
                if left.hasPrefix(fence),
                    left.dropFirst(fence.count).allSatisfy({ $0.isWhitespace || $0 == fence.first })
                {
                    endCode()
                } else {
                    source.append(line)
                }
                continue
            }
            if let c = left.first, c == "\u{60}" || c == "~" {
                let run = left.prefix(while: { $0 == c })
                if run.count >= 3 {
                    flush()
                    fence = String(run)
                    let name = left.dropFirst(run.count).split(whereSeparator: \.isWhitespace).first ?? ""
                    language = String(name.filter { $0.isLetter || $0.isNumber || "+#-.".contains($0) }.prefix(24))
                    continue
                }
            }
            if left.first == ">" {
                if !paragraph.isEmpty { flush() }
                quoted.append(left.dropFirst().drop(while: { $0 == " " }))
                continue
            }
            if !quoted.isEmpty { flush() }
            if left.isEmpty {
                flush()
                continue
            }
            if line.contains("|"), let table = AnswerTable.parse(in: lines, at: index, budget: cellsLeft) {
                flush()
                parts.append(.table(table))
                cellsLeft -= table.columns.count * table.rows.count
                skipTo = index + table.rows.count + 1
                continue
            }
            if left == "---" || left == "***" {
                flush()
                parts.append(.divider)
                continue
            }
            let hashes = left.prefix(while: { $0 == "#" }).count
            if (1...6).contains(hashes), left.dropFirst(hashes).first == " " {
                flush()
                parts.append(.title(inline(String(left.dropFirst(hashes + 1))), hashes))
            } else if left.hasPrefix("- ") || left.hasPrefix("* ") {
                flush()
                parts.append(.paragraph(inline("• " + left.dropFirst(2))))
            } else {
                paragraph.append(line)
            }
        }
        if !fence.isEmpty { endCode() }
        flush()
        return parts
    }
}

struct AgentAnswer: View {
    let text: String
    let open: (URL) -> Void
    @Environment(\.theme) private var theme
    @State private var rendered: [AnswerBlock] = []
    @State private var displayed = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 11) {
            if displayed != text {
                Text(verbatim: text).textSelection(.enabled)
            } else {
                ForEach(rendered.indices, id: \.self) { index in
                    switch rendered[index] {
                    case .paragraph(let value): Text(value).textSelection(.enabled).lineSpacing(3)
                    case .title(let value, let depth):
                        Text(value).textSelection(.enabled).font(depth <= 2 ? .title3.bold() : .headline)
                            .padding(.top, index == 0 ? 0 : 6)
                    case .quote(let value):
                        HStack(spacing: 12) {
                            Capsule().fill(theme.tint).frame(width: 3)
                            Text(value).textSelection(.enabled).foregroundStyle(.secondary).lineSpacing(3)
                        }.fixedSize(horizontal: false, vertical: true)
                    case .table(let table): AnswerTableView(table: table)
                    case .divider: Divider()
                    case .code(let lang, let source): CodeBlock(language: lang, source: source)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .environment(
            \.openURL,
            OpenURLAction { url in
                guard let scheme = url.scheme?.lowercased(), ["http", "https"].contains(scheme),
                    (try? Site(url.absoluteString)) != nil
                else { return .discarded }
                open(url)
                return .handled
            }
        )
        .task(id: text) {
            let result = await AnswerBlock.format(text)
            guard !Task.isCancelled else { return }
            rendered = result
            displayed = text
        }
    }
}

private struct CodeBlock: View {
    let language, source: String
    @Environment(\.theme) private var theme
    @State private var wraps = false
    @State private var copied = false
    @State private var expanded = false

    var body: some View {
        let long = source.utf8.count > 12_000 && !expanded
        let content = Text(verbatim: long ? String(source.prefix(5000)) : source)
            .font(.system(.callout, design: .monospaced)).textSelection(.enabled).lineSpacing(2)
            .frame(maxWidth: .infinity, alignment: .leading).padding(14)
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 4) {
                Image(systemName: "chevron.left.forwardslash.chevron.right").foregroundStyle(theme.tint)
                Text(verbatim: language.isEmpty ? String(localized: "Code") : language)
                    .font(.caption.weight(.semibold).monospaced()).lineLimit(1)
                Spacer()
                Button("Wrap lines", systemImage: wraps ? "arrow.left.and.right" : "return") { wraps.toggle() }
                    .frame(minWidth: 44, minHeight: 44).accessibilityValue(wraps ? Text("On") : Text("Off"))
                Button(copied ? "Copied" : "Copy code", systemImage: copied ? "checkmark" : "doc.on.doc") {
                    UIPasteboard.general.string = source
                    copied = true
                }.frame(minWidth: 44, minHeight: 44).accessibilityIdentifier("copy-code")
            }.font(.subheadline).labelStyle(.iconOnly)
                .padding(.leading, 14).padding(.trailing, 4)
                .background(theme.tint.opacity(0.07))
            if wraps { content } else { ScrollView(.horizontal) { content } }
            if long {
                Button("Show full code") { expanded = true }.font(.subheadline).padding([.bottom, .horizontal], 14)
            }
        }
        .background(theme.backdrop, in: .rect(cornerRadius: 16))
        .clipShape(.rect(cornerRadius: 16))
        .overlay { RoundedRectangle(cornerRadius: 16).strokeBorder(.quaternary).allowsHitTesting(false) }
        .task(id: copied) {
            guard copied else { return }
            try? await Task.sleep(for: .seconds(1.4))
            if !Task.isCancelled { copied = false }
        }
    }
}
