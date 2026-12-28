import Foundation

/// The small HTML that is read in a line of an answer: what says how words look, in pairs with nothing in them but
/// their name; a link and a picture, by where they lead; a line break and a comment. What else those say goes. All
/// that is no such tag is text, as words are that name one. The rules are the window's (`talk/html.rs`).
enum MarkdownTag {
    /// The pairs, and how what is between them looks.
    static let pairs: [(name: [Character], look: @Sendable (inout MarkdownSpan) -> Void)] = {
        var all = [(name: [Character], look: @Sendable (inout MarkdownSpan) -> Void)]()
        func add(_ names: String, _ look: @escaping @Sendable (inout MarkdownSpan) -> Void) {
            all += names.split(separator: " ").map { (Array($0), look) }
        }
        add("b strong h1 h2 h3 h4 h5 h6") { $0.bold = true }
        add("i em cite dfn var") { $0.italic = true }
        add("s strike del") { $0.strike = true }
        add("u ins") { $0.under = true }
        add("code kbd samp tt") { $0.code = true }
        add("sub") { $0.sub = true }
        add("sup") { $0.sup = true }
        add("mark") { $0.mark = true }
        add("small") { $0.small = true }
        return all
    }()

    /// Whether `name` stands at `at`, in letters of any size.
    static func says(_ c: [Character], _ at: Int, _ name: some Collection<Character>) -> Bool {
        let end = at + name.count
        return end <= c.count
            && zip(c[at..<max(at, end)], name).allSatisfy { $0 == $1 || $0.isASCII && $0.lowercased() == String($1) }
    }

    /// And `>` right behind it.
    static func named(_ c: [Character], _ at: Int, _ name: some Collection<Character>) -> Bool {
        at + name.count < c.count && c[at + name.count] == ">" && says(c, at, name)
    }

    /// What the tag `name` that begins at `at` says beside its name, and where the tag ends. None where it is no
    /// such tag, or does not end.
    static func said(_ c: [Character], _ at: Int, _ name: String) -> (said: [String: String], end: Int)? {
        var i = at + 1 + name.count
        guard c[at] == "<", says(c, at + 1, name), i < c.count, c[i].isWhitespace || c[i] == ">" || c[i] == "/" else {
            return nil
        }
        var said = [String: String]()
        while true {
            while i < c.count, c[i].isWhitespace || c[i] == "/" { i += 1 }
            if i < c.count, c[i] == ">" { return (said, i + 1) }
            let from = i
            while i < c.count, !c[i].isWhitespace, !"=>/<\"'".contains(c[i]) { i += 1 }
            guard i > from else { return nil }
            let key = String(c[from..<i]).lowercased()
            var value = ""
            if i < c.count, c[i] == "=" {
                i += 1
                let quote = i < c.count && (c[i] == "\"" || c[i] == "'") ? c[i] : nil
                let begins = quote == nil ? i : i + 1
                guard let end = c.indices.dropFirst(begins).first(where: { k in
                    quote.map { c[k] == $0 } ?? (c[k].isWhitespace || c[k] == ">")
                }) else { return nil }
                value = String(c[begins..<end])
                i = quote == nil ? end : end + 1
            }
            if said[key] == nil { said[key] = value }
        }
    }

    /// Where one leads, a sign that HTML spells out as the sign it is.
    static func target(_ value: String?) -> String? {
        var value = value ?? ""
        if value.contains("&") {
            for (spelt, sign) in [("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")] { value = value.replacing(spelt, with: sign) }
        }
        value = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return value.isEmpty ? nil : value
    }

    /// Whether what a text that streams ends with is a tag half written: its name, or a link or a picture before
    /// its `>`.
    static func half(_ c: [Character], _ at: Int) -> Bool {
        let written = String(c[(at + 1)...].prefix(9)).lowercased()
        let name = written.hasPrefix("/") ? String(written.dropFirst()) : written
        return pairs.contains { String($0.name).hasPrefix(name) }
            || ["br/", "br /", "!--", "a ", "img "].contains { $0.hasPrefix(name) }
            || ["a ", "img "].contains { written.hasPrefix($0) } && !c[at...].contains(">")
    }
}
