import Foundation
import MoonshipLink

struct CommandSearch {
    private let query: String
    private let terms: [String]

    init(_ text: String) {
        query = Self.normalize(text.trimmingCharacters(in: .whitespacesAndNewlines))
        terms = query.split(whereSeparator: \.isWhitespace).map(String.init)
    }
    static func normalize(_ text: String) -> String {
        text.folding(
            options: [.diacriticInsensitive, .widthInsensitive, .caseInsensitive],
            locale: Locale(identifier: "en_US_POSIX")
        )
        .replacingOccurrences(of: "ı", with: "i")
    }

    func score(_ title: String, _ extra: String = "") -> Int? {
        guard !terms.isEmpty else { return 0 }
        let label = Self.normalize(title)
        if label == query { return 0 }
        if label.hasPrefix(query) { return 1 }
        if label.contains(query) { return 2 }
        let tokens = label + " " + Self.normalize(extra)
        if terms.allSatisfy({ tokens.contains($0) }) { return 3 }
        return nil
    }

    var isEmpty: Bool { terms.isEmpty }

    func matches(_ computer: TailComputer) -> Bool {
        isEmpty
            || score(computer.name, [computer.address, computer.system, computer.dns ?? ""].joined(separator: " "))
                != nil
    }
}
