import Foundation

/// Characters that change what words look like without being seen: the marks
/// that turn a line's direction, the separators no shell reads as a line's
/// end, and control characters. Pasted words may bring them from a page that
/// shows one command and copies another, so they are told before the words go.
enum HiddenCharacters {
    static func hides(_ value: Unicode.Scalar) -> Bool {
        if value.isASCII { return (value.value < 32 || value.value == 127) && !["\t", "\n", "\r"].contains(value) }
        return value.properties.isBidiControl || value == "\u{2028}" || value == "\u{2029}"
            || value.properties.generalCategory == .control
    }

    static func count(in words: String) -> Int {
        words.unicodeScalars.reduce(0) { hides($1) ? $0 + 1 : $0 }
    }

    static func removed(from words: String) -> String {
        String(String.UnicodeScalarView(words.unicodeScalars.filter { !hides($0) }))
    }
}
