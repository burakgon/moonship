import Foundation

/// Only the review copy is made visible. The terminal encoder gets the
/// original input, including its line endings.
struct PastePreview {
    let text: String
    let lines: Int

    init(_ input: String) {
        var display = String.UnicodeScalarView()
        var count = 1
        var afterReturn = false
        for value in input.unicodeScalars {
            defer { afterReturn = value == "\r" }
            if value == "\n" && afterReturn { continue }
            if value == "\n" || value == "\r" {
                display.append("\n")
                count += 1
            } else if value.properties.isBidiControl || value == "\u{2028}" || value == "\u{2029}"
                || (value.properties.generalCategory == .control && value != "\t")
            {
                display.append(contentsOf: String(format: "⟨U+%04X⟩", value.value).unicodeScalars)
            } else {
                display.append(value)
            }
        }
        text = String(display)
        lines = count
    }
}
