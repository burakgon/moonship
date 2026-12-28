import Foundation

/// Keys known by their form, for one that is pasted among a person's words: each service gives its
/// own a beginning and a length. Only a whole word of a form listed here counts, alone on its line or
/// as `NAME=value`. A wrong guess would take words out of a message, so any other is left as it is.
/// The same forms as the computer's own (`chat/secrets/forms.rs`).
///
/// The forms, the names that builds publish and what looks random are T3 Code's
/// (`packages/client-runtime/src/secretRequest.ts`), under the MIT License: see LICENSE-T3CODE.
public enum KnownKeys {
    /// One that was found.
    public struct Found: Equatable, Sendable {
        /// By its own `NAME=`, or by its form.
        public let name: String
        public let value: String
    }

    /// The letters a part of a key is made of.
    private enum Of {
        case hex, digits, letters
        /// Letters and digits; and those with `_` and `-`.
        case word, wide

        func has(_ c: UInt8) -> Bool {
            let digit = (0x30...0x39).contains(c), letter = (0x41...0x5a).contains(c) || (0x61...0x7a).contains(c)
            return switch self {
            case .hex: digit || (0x61...0x66).contains(c)
            case .digits: digit
            case .letters: letter
            case .word: digit || letter
            case .wide: digit || letter || c == 0x5f || c == 0x2d
            }
        }
    }

    /// What follows a key's beginning, in its order: so many letters, or these.
    private enum Part {
        case many(Of, Int, Int)
        case these(String)
    }

    /// Whether what follows is looked at too: a name in camel case and a slug can have a beginning and
    /// a length of these.
    private enum Looks { case random, randomLetters, any }

    private struct Form {
        let name: String
        let begins: [String]
        let then: [Part]
        let looks: Looks
    }

    private static let openAI = ["sk-proj-", "sk-svcacct-", "sk-admin-"]
    /// The most a line with a key says.
    private static let most = 512
    /// The longest name of one.
    private static let longest = 64

    private static let services: [Form] = {
        var all = [Form]()
        func form(_ name: String, _ begins: [String], _ then: [Part], _ looks: Looks = .random) {
            all.append(Form(name: name, begins: begins, then: then, looks: looks))
        }
        form("OPENROUTER_API_KEY", ["sk-or-v1-"], [.many(.hex, 64, 64)], .any)
        form("ANTHROPIC_API_KEY", ["sk-ant-api03-", "sk-ant-admin01-"], [.many(.wide, 93, 93), .these("AA")])
        form("CLAUDE_CODE_OAUTH_TOKEN", ["sk-ant-oat01-"], [.many(.wide, 80, 120)])
        for (first, last) in [(74, 74), (74, 58), (58, 74), (58, 58)] {
            form("OPENAI_API_KEY", openAI, [.many(.wide, first, first), .these("T3BlbkFJ"), .many(.wide, last, last)])
        }
        form("OPENAI_API_KEY", ["sk-"], [.many(.word, 20, 20), .these("T3BlbkFJ"), .many(.word, 20, 20)])
        form("GITHUB_TOKEN", ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"], [.many(.word, 36, 36)])
        form("GITHUB_TOKEN", ["github_pat_"], [.many(.word, 22, 22), .these("_"), .many(.word, 59, 59)])
        form("GOOGLE_API_KEY", ["AIza"], [.many(.wide, 35, 35)])
        form("GROQ_API_KEY", ["gsk_"], [.many(.word, 52, 52)])
        form("XAI_API_KEY", ["xai-"], [.many(.word, 80, 80)])
        form("HF_TOKEN", ["hf_"], [.many(.letters, 34, 34)], .randomLetters)
        form("PERPLEXITY_API_KEY", ["pplx-"], [.many(.word, 48, 48)])
        form("REPLICATE_API_TOKEN", ["r8_"], [.many(.word, 37, 37)])
        form("STRIPE_SECRET_KEY", ["sk_live_", "sk_test_", "rk_live_", "rk_test_"], [.many(.word, 24, 247)])
        form("NPM_TOKEN", ["npm_"], [.many(.word, 36, 36)])
        form("LINEAR_API_KEY", ["lin_api_"], [.many(.word, 40, 40)])
        form("SENDGRID_API_KEY", ["SG."], [.many(.wide, 22, 22), .these("."), .many(.wide, 43, 43)])
        let numbers: [Part] = [.many(.digits, 6, most), .these("-")]
        let slack = ["xoxb-", "xoxp-"], end: [Part] = [.many(.word, 24, 64)]
        form("SLACK_TOKEN", slack, numbers + numbers + end, .any)
        form("SLACK_TOKEN", slack, numbers + numbers + numbers + end, .any)
        return all
    }()

    /// What builds put into the pages they make: the value of such a name is one its owner publishes
    /// anyway.
    private static let published = [
        "NEXT_PUBLIC_", "NUXT_PUBLIC_", "EXPO_PUBLIC_", "PUBLIC_", "VITE_", "REACT_APP_", "VUE_APP_", "GATSBY_",
        "STORYBOOK_",
    ]

    /// A random text has small letters, two capitals side by side and a digit somewhere; a name in
    /// camel case and a slug of words almost never do.
    private static func random(_ text: ArraySlice<UInt8>, digits: Bool) -> Bool {
        func capital(_ c: UInt8) -> Bool { (0x41...0x5a).contains(c) }
        return text.contains { (0x61...0x7a).contains($0) }
            && zip(text, text.dropFirst()).contains { capital($0) && capital($1) }
            && (!digits || text.contains { Of.digits.has($0) })
    }

    /// What follows the beginning, where `value` has this form.
    private static func body(_ form: Form, _ value: [UInt8]) -> ArraySlice<UInt8>? {
        guard let begins = form.begins.first(where: { value.starts(with: $0.utf8) }) else { return nil }
        let body = value[begins.utf8.count...]
        var left = body
        for part in form.then {
            switch part {
            case .these(let these):
                guard left.starts(with: these.utf8) else { return nil }
                left = left.dropFirst(these.utf8.count)
            case .many(let of, let least, let most):
                let many = left.prefix(most).prefix { of.has($0) }.count
                guard many >= least else { return nil }
                left = left.dropFirst(many)
            }
        }
        guard left.isEmpty else { return nil }
        // The same end of every key of a service says nothing of this one.
        guard case .these(let end)? = form.then.last else { return body }
        return body.dropLast(end.utf8.count)
    }

    private static func service(of value: String) -> String? {
        let bytes = Array(value.utf8)
        for form in services {
            guard let body = body(form, bytes) else { continue }
            return form.looks == .any || random(body, digits: form.looks == .random) ? form.name : nil
        }
        return nil
    }

    private static func isBlank(_ c: Character) -> Bool { c == " " || c == "\t" }

    /// `NAME=value` as a shell reads it, with `export`, quotes and what is said behind a `#`.
    private static func assigned(_ line: Substring) -> (name: String, value: String)? {
        if line.hasPrefix("export"), let next = line.dropFirst(6).first, isBlank(next),
            let found = pair(line.dropFirst(6).drop(while: isBlank))
        {
            return found
        }
        return pair(line)
    }

    private static func pair(_ line: Substring) -> (name: String, value: String)? {
        let name = line.prefix { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "_") }
        guard !name.isEmpty, name.count <= longest, name.first?.isNumber == false else { return nil }
        var rest = line.dropFirst(name.count).drop(while: isBlank)
        guard rest.first == "=" else { return nil }
        rest = rest.dropFirst().drop(while: isBlank)
        let quote = rest.first.flatMap { $0 == "\"" || $0 == "'" ? $0 : nil }
        if quote != nil { rest = rest.dropFirst() }
        let value = rest.prefix { !$0.isWhitespace && $0 != "\"" && $0 != "'" && $0 != "#" }
        var after = rest.dropFirst(value.count)
        if let quote {
            guard after.first == quote else { return nil }
            after = after.dropFirst()
        }
        after = after.drop(while: isBlank)
        guard !value.isEmpty, after.isEmpty || after.first == "#" else { return nil }
        return (String(name), String(value))
    }

    /// The key that `words` are, where that is all they say.
    public static func key(in words: String) -> Found? {
        guard words.utf8.count <= 4 * most else { return nil }
        let said = words.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !said.isEmpty, said.utf16.count <= most, !said.contains(where: \.isNewline) else { return nil }
        let assigned = assigned(said[...])
        if let name = assigned?.name.uppercased(), published.contains(where: name.hasPrefix) { return nil }
        let value = assigned?.value ?? said
        guard let name = service(of: value) else { return nil }
        return Found(name: assigned?.name ?? name, value: value)
    }
}

/// It says which key it is, and never the key.
extension KnownKeys.Found: CustomStringConvertible, CustomDebugStringConvertible, CustomReflectable {
    public var description: String { "\(name), \(value.count) letters" }
    public var debugDescription: String { description }
    public var customMirror: Mirror { Mirror(self, children: ["name": name]) }
}
