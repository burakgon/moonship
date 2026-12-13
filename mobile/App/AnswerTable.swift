import SwiftUI

/// Rectangular Markdown tables only. A literal pipe must be escaped, including
/// in inline code. Leave unsupported or oversized blocks in the original text.
struct AnswerTable: Equatable, Sendable {
    enum Column: Sendable { case left, center, right }
    let columns: [Column]
    let rows: [[AttributedString]]
    let source: String

    static func parse(in lines: [Substring], at start: Int, budget: Int) -> Self? {
        guard budget >= 4, lines.indices.contains(start), lines.indices.contains(start + 2),
            lines[start + 1].utf8.count <= 1024, lines[start + 1].contains("-"),
            lines[start + 1].allSatisfy({ $0 == "|" || $0 == ":" || $0 == "-" || $0.isWhitespace }),
            let separator = cells(lines[start + 1]), let head = cells(lines[start]),
            head.count == separator.count, head.contains(where: { !$0.isEmpty })
        else { return nil }
        var columns: [Column] = []
        for entry in separator {
            let left = entry.first == ":"
            let right = entry.last == ":"
            let rule = entry.dropFirst(left ? 1 : 0).dropLast(right ? 1 : 0)
            guard !rule.isEmpty, rule.allSatisfy({ $0 == "-" }) else { return nil }
            columns.append(right ? (left ? .center : .right) : .left)
        }
        var table = [head]
        var end = start + 2
        while lines.indices.contains(end), let row = cells(lines[end]), row.count == head.count {
            guard table.count < 96, (table.count + 1) * head.count <= budget else { return nil }
            table.append(row)
            end += 1
        }
        guard table.count > 1 else { return nil }
        return Self(
            columns: columns, rows: table.map { $0.map(AnswerBlock.inline) },
            source: lines[start..<end].joined(separator: "\n"))
    }

    private static func cells(_ row: Substring) -> [String]? {
        guard row.utf8.count <= 8192, row.contains("|") else { return nil }
        var cells = [String]()
        var value = ""
        var escaped = false
        var lastWasSeparator = false
        let raw = row.trimmingCharacters(in: .whitespaces)
        for c in raw.dropFirst(raw.first == "|" ? 1 : 0) {
            lastWasSeparator = c == "|" && !escaped
            if escaped {
                if c != "|" { value.append("\\") }
                value.append(c)
                escaped = false
            } else if c == "\\" {
                escaped = true
            } else if lastWasSeparator {
                guard cells.count < 16 else { return nil }
                cells.append(value.trimmingCharacters(in: .whitespaces))
                value = ""
            } else {
                value.append(c)
            }
        }
        if escaped { value.append("\\") }
        if !lastWasSeparator { cells.append(value.trimmingCharacters(in: .whitespaces)) }
        return (2...16).contains(cells.count) ? cells : nil
    }
}

struct AnswerTableView: View {
    let table: AnswerTable
    @Environment(\.theme) private var theme
    @State private var expanded = false
    @State private var copied = false
    @ScaledMetric(relativeTo: .callout) private var width = 228.0

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 2) {
                Button("Open table", systemImage: "arrow.up.left.and.arrow.down.right") { expanded = true }
                    .accessibilityIdentifier("open-table")
                    .font(.subheadline.weight(.medium))
                    .frame(minHeight: 44)
                Spacer()
                Button(copied ? "Copied" : "Copy table", systemImage: copied ? "checkmark" : "doc.on.doc") {
                    UIPasteboard.general.string = table.source
                    copied = true
                }
                .accessibilityIdentifier("copy-table")
                .labelStyle(.iconOnly).buttonStyle(IconAction())
            }.padding(.leading, 14).padding(.trailing, 4)
            ScrollView(.horizontal) { grid(limit: 6) }
            if table.rows.count > 6 {
                Button("Show all rows") { expanded = true }.font(.subheadline).frame(minHeight: 44)
            }
        }
        .background(theme.backdrop, in: .rect(cornerRadius: 16))
        .clipShape(.rect(cornerRadius: 16))
        .overlay { RoundedRectangle(cornerRadius: 16).strokeBorder(.quaternary).allowsHitTesting(false) }
        .fullScreenCover(isPresented: $expanded) {
            NavigationStack {
                ScrollView([.horizontal, .vertical]) { grid(limit: table.rows.count).padding() }
                    .sheetTitle("Table")
                    .toolbar { ShareLink(item: table.source) }
            }
        }
        .task(id: copied) {
            guard copied else { return }
            try? await Task.sleep(for: .seconds(1.4))
            if !Task.isCancelled { copied = false }
        }
    }

    private func grid(limit: Int) -> some View {
        Grid(alignment: .topLeading, horizontalSpacing: 0, verticalSpacing: 0) {
            ForEach(0..<min(limit, table.rows.count), id: \.self) { row in
                GridRow {
                    ForEach(table.columns.indices, id: \.self) { col in
                        let alignment = alignment(table.columns[col])
                        Text(table.rows[row][col])
                            .font(row == 0 ? .callout.weight(.semibold) : .callout)
                            .monospacedDigit().textSelection(.enabled)
                            .multilineTextAlignment(alignment)
                            .frame(minWidth: 48, maxWidth: width, alignment: Alignment(alignment))
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.horizontal, 13).padding(.vertical, 10)
                            .accessibilityAddTraits(row == 0 ? .isHeader : [])
                    }
                }
                .background(
                    row == 0 ? theme.tint.opacity(0.12) : Color.primary.opacity(row.isMultiple(of: 2) ? 0.04 : 0))
            }
        }.accessibilityIdentifier("answer-table")
    }

    private func alignment(_ column: AnswerTable.Column) -> TextAlignment {
        switch column {
        case .left: .leading
        case .right: .trailing
        case .center: .center
        }
    }
}

extension Alignment {
    fileprivate init(_ text: TextAlignment) {
        switch text {
        case .leading: self = .leading
        case .trailing: self = .trailing
        case .center: self = .center
        }
    }
}
