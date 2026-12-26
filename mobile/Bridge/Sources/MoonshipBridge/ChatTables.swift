/// A table of an answer as it is copied: as Markdown, as a file of values, and as cells that a
/// spreadsheet takes. As the window writes them (`table_copies`, `talk/text.rs`).
public struct ChatTableCopies: Equatable, Sendable {
    public let markdown: String
    public let csv: String
    public let cells: String

    public init(align: [String], head: [[MarkdownSpan]], rows: [[[MarkdownSpan]]]) {
        let columns = max(1, head.count, rows.map(\.count).max() ?? 0)
        let all = ([head] + rows).map { row in
            (0..<columns).map { row.indices.contains($0) ? row[$0].map(\.text).joined() : "" }
        }
        var (markdown, csv, cells) = ("", "", "")
        for (at, row) in all.enumerated() {
            let words = row.map { $0.replacing("|", with: "\\|").replacing("\n", with: " ") }
            markdown += "| " + words.joined(separator: " | ") + " |\n"
            if at == 0 {
                let marks = (0..<columns).map { column in
                    switch align.indices.contains(column) ? align[column] : "none" {
                    case "left": ":---"
                    case "center": ":---:"
                    case "right": "---:"
                    default: "---"
                    }
                }
                markdown += "| " + marks.joined(separator: " | ") + " |\n"
            }
            let quoted = row.map { word in
                word.unicodeScalars.contains { ",\"\n\r".unicodeScalars.contains($0) }
                    ? "\"" + word.replacing("\"", with: "\"\"") + "\"" : word
            }
            csv += quoted.joined(separator: ",") + "\r\n"
            let plain = row.map { String(String.UnicodeScalarView($0.unicodeScalars.map { "\t\n\r".unicodeScalars.contains($0) ? " " : $0 })) }
            cells += plain.joined(separator: "\t") + "\n"
        }
        (self.markdown, self.csv, self.cells) = (markdown, csv, cells)
    }
}
