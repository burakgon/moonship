import Foundation
import Testing

@testable import MoonshipBridge

private struct Case: Sendable {
    let name, md: String
    let open: Bool
    /// The blocks it gives, as the file writes them.
    let blocks: Data
}

/// The cases every Moonship client reads alike, and those of the clients
/// that draw diagrams and formulas, which tell whether a fence is still open.
private let cases = read("cases")
private let drawn = read("drawn")

private func read(_ name: String) -> [Case] {
    let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .appending(path: "crates/moonship/tests/markdown/cases.json")
    guard let data = try? Data(contentsOf: file),
        let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
        let list = root[name] as? [[String: Any]]
    else { return [] }
    return list.compactMap { item in
        guard let md = item["md"] as? String,
            let blocks = try? JSONSerialization.data(withJSONObject: item["blocks"] ?? [Any]())
        else { return nil }
        return Case(name: item["name"] as? String ?? "", md: md, open: item["open"] as? Bool ?? false, blocks: blocks)
    }
}

/// As the cases write them: members that are false or empty are left out.
private func plain(_ value: Any) -> Any? {
    switch value {
    case let object as [String: Any]:
        var kept = [String: Any]()
        for (key, member) in object {
            // An unchecked box is a box: its false stays.
            if key == "check" {
                kept[key] = member
            } else if let member = plain(member) {
                kept[key] = member
            }
        }
        return kept
    case let list as [Any]:
        return list.compactMap { plain($0) ?? NSNull() }
    case let number as NSNumber where CFGetTypeID(number) == CFBooleanGetTypeID():
        return number.boolValue ? true : nil
    default:
        return value
    }
}

private func json(_ spans: [MarkdownSpan]) -> [[String: Any]] {
    spans.map { span in
        var object: [String: Any] = [
            "text": span.text, "bold": span.bold, "italic": span.italic, "strike": span.strike, "code": span.code,
        ]
        if let link = span.link { object["link"] = link }
        if let formula = span.formula { object["formula"] = formula }
        return object
    }
}

private func json(_ block: MarkdownBlock) -> [String: Any] {
    switch block {
    case .paragraph(let spans): ["kind": "paragraph", "spans": json(spans)]
    case .heading(let level, let spans): ["kind": "heading", "level": level, "spans": json(spans)]
    case .code(let lang, let text, let open): ["kind": "code", "lang": lang, "text": text, "open": open]
    case .formula(let text, _): ["kind": "formula", "text": text]
    case .quote(let blocks): ["kind": "quote", "blocks": blocks.map(json)]
    case .list(let ordered, let start, let items):
        [
            "kind": "list", "ordered": ordered, "start": ordered ? start as Any : false,
            "items": items.map { item in
                var object: [String: Any] = ["blocks": item.blocks.map(json)]
                if let check = item.check { object["check"] = check ? true : NSNumber(value: false) }
                return object
            },
        ]
    case .rule: ["kind": "rule"]
    case .table(let align, let head, let rows):
        ["kind": "table", "align": align, "head": head.map(json), "rows": rows.map { $0.map(json) }]
    }
}

@Suite struct ChatMarkdownCases {
    @Test func theSharedCasesAreThere() {
        #expect(cases.count >= 100 && drawn.count >= 37)
    }

    @Test(arguments: cases.indices)
    func aCaseReadsAsWritten(_ index: Int) throws {
        try reads(cases[index]) { block in
            var block = block
            block["open"] = nil
            return block
        }
    }

    @Test(arguments: drawn.indices)
    func aCaseOfWhatIsDrawnReadsAsWritten(_ index: Int) throws {
        try reads(drawn[index]) { $0 }
    }

    private func reads(_ item: Case, as told: ([String: Any]) -> [String: Any]) throws {
        let expected = plain(try JSONSerialization.jsonObject(with: item.blocks))
        let got = plain(ChatMarkdown.blocks(item.md, open: item.open).map(json).map(told))
        let want = NSArray(array: expected as? [Any] ?? [])
        let have = NSArray(array: got as? [Any] ?? [])
        #expect(want == have, "\(item.name)\nwant \(want)\nhave \(have)")
    }
}
