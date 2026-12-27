import Foundation

/// How the folder of a new project is spelled from the name a person types: as
/// tools accept it. `docs/cases/folders.txt` has the rules, and the window and
/// Android do the same. The project keeps the name as it was typed.
public enum FolderName {
    /// So many characters at most.
    private static let longest = 64

    /// The letters from a to z with marks, by the letter they are without them.
    private static let marked: [Unicode.Scalar: Unicode.Scalar] = {
        let all: [(Unicode.Scalar, String)] = [
            ("a", "àáâãäåāăąǎǟǡǻȁȃȧḁạảấầẩẫậắằẳẵặ"), ("b", "ḃḅḇ"), ("c", "çćĉċčḉ"), ("d", "ďḋḍḏḑḓ"),
            ("e", "èéêëēĕėęěȅȇȩḕḗḙḛḝẹẻẽếềểễệ"), ("f", "ḟ"), ("g", "ĝğġģǧǵḡ"), ("h", "ĥȟḣḥḧḩḫẖ"),
            ("i", "ìíîïĩīĭįǐȉȋḭḯỉị"), ("j", "ĵǰ"), ("k", "ķǩḱḳḵ"), ("l", "ĺļľḷḹḻḽ"), ("m", "ḿṁṃ"),
            ("n", "ñńņňǹṅṇṉṋ"), ("o", "òóôõöōŏőơǒǫǭȍȏȫȭȯȱṍṏṑṓọỏốồổỗộớờởỡợ"), ("p", "ṕṗ"), ("r", "ŕŗřȑȓṙṛṝṟ"),
            ("s", "śŝşšșṡṣṥṧṩ"), ("t", "ţťțṫṭṯṱẗ"), ("u", "ùúûüũūŭůűųưǔǖǘǚǜȕȗṳṵṷṹṻụủứừửữự"), ("v", "ṽṿ"),
            ("w", "ŵẁẃẅẇẉẘ"), ("x", "ẋẍ"), ("y", "ýÿŷȳẏẙỳỵỷỹ"), ("z", "źżžẑẓẕ"),
        ]
        return all.reduce(into: [:]) { letters, row in
            for scalar in row.1.precomposedStringWithCanonicalMapping.unicodeScalars { letters[scalar] = row.0 }
        }
    }()

    /// Letters that are others, or two.
    private static let others: [Unicode.Scalar: String] = [
        "ß": "ss", "æ": "ae", "œ": "oe", "ø": "o", "đ": "d", "ð": "d", "ł": "l", "þ": "th", "ı": "i", "ǿ": "o",
    ]

    /// Spaces, punctuation and pictures from U+00C0 on.
    private static func between(_ scalar: Unicode.Scalar) -> Bool {
        switch scalar.value {
        case 0xd7, 0xf7, 0x2000...0x2bff, 0x3000...0x3004, 0x3008...0x3020, 0x3030, 0xe000...0xf8ff, 0xfe00...0xfe1f,
            0xfe30...0xfe4f, 0xfeff, 0xff00...0xff0f, 0xff1a...0xff20, 0xff3b...0xff40, 0xff5b...0xff65,
            0x1f000...0x1faff, 0xe0000...:
            true
        default: false
        }
    }

    /// The folder of a project called `name`; nil where nothing of it is a
    /// letter or a digit.
    public static func spelled(_ name: String) -> String? {
        var out = [Unicode.Scalar]()
        for scalar in name.unicodeScalars.flatMap({ $0.properties.lowercaseMapping.unicodeScalars }) {
            let last = out.last
            if (0x300...0x36f).contains(scalar.value), let last, ("a"..."z").contains(last) { continue }
            if let letters = others[scalar] {
                out += letters.unicodeScalars
            } else if let letter = marked[scalar] {
                out.append(letter)
            } else if ("a"..."z").contains(scalar) || ("0"..."9").contains(scalar)
                || scalar.value >= 0xc0 && !between(scalar)
            {
                out.append(scalar)
            } else if let last, last != "-" {
                out.append("-")
            }
        }
        out = Array(out.prefix(longest))
        while out.last == "-" { out.removeLast() }
        return out.isEmpty ? nil : String(String.UnicodeScalarView(out))
    }
}
