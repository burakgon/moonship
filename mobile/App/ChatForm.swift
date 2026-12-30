import Foundation
import MoonshipBridge
import MoonshipLink

/// What a server of the agent's asks its person to fill in, as its card has it (0.51). Without a
/// field it asks a yes or a no.
struct ChatForm: Equatable {
    struct Field: Hashable, Identifiable {
        enum Kind: String {
            case text, number, whole, yes, one, many, date, time, email, address

            /// It is written, with the keyboard.
            var written: Bool { [.text, .number, .whole, .email, .address].contains(self) }
        }

        struct Choice: Hashable, Identifiable {
            let id: String
            let name: String
        }

        let id: String
        let name: String
        let about: String?
        /// One of a kind this app does not know yet is words.
        let kind: Kind
        let needed: Bool
        /// The least and the most a number may be.
        let min: Double?
        let max: Double?
        /// How many letters it has, or how many choices, at the least and at the most.
        let least: Int?
        let most: Int?
        let choices: [Choice]
        /// What the server put in: the person sees it, and can change it.
        let value: [String]

        init(_ told: ChatValue) {
            id = told["id"]?.string ?? ""
            let name = ChatAsk.words(told["name"]?.string).map { ChatVisible.text($0) }
            self.name = name ?? id
            about = ChatAsk.words(told["about"]?.string).map { ChatVisible.text($0) }
            let kind = told["type"]?.string.flatMap(Kind.init(rawValue:)) ?? .text
            self.kind = kind
            needed = told["needed"]?.bool == true
            min = told["min"]?.number
            max = told["max"]?.number
            least = told["least"]?.int
            most = told["most"]?.int
            let choices = (told["choices"]?.array ?? []).map { choice in
                let id = choice["id"]?.string ?? ""
                return Choice(id: id, name: ChatAsk.words(choice["name"]?.string).map { ChatVisible.text($0) } ?? id)
            }
            self.choices = choices
            let given = told["value"].map(Self.shown) ?? []
            value = kind == .one || kind == .many ? given.filter { one in choices.contains { $0.id == one } } : given
        }

        /// A value as it stands in its field.
        private static func shown(_ value: ChatValue) -> [String] {
            switch value {
            case .string(let words): words.isEmpty ? [] : [words]
            case .number(let number): [ChatForm.shown(number)]
            case .bool(let on): [on ? "true" : "false"]
            case .array(let all): all.flatMap(shown)
            default: []
            }
        }
    }

    let ask: String
    /// What it asks, in the server's words.
    let title: String
    let server: String
    let fields: [Field]

    init?(_ item: ChatItem) {
        guard item["of"]?.string == "form" else { return nil }
        ask = item.id
        title = ChatAsk.words(item["title"]?.string).map { ChatVisible.text($0) } ?? ""
        server = ChatAsk.words(item["server"]?.string).map { ChatVisible.text($0) } ?? ""
        fields = (item["fields"]?.array ?? []).map(Field.init)
    }

    /// What makes it the same form, asked again under another id: who asks, what, and its fields.
    var print: String {
        ([server, title] + fields.flatMap { [$0.id, $0.kind.rawValue] + $0.choices.map(\.id) })
            .joined(separator: "\u{1F}")
    }

    /// A number as a person writes it: a whole one without its point.
    static func shown(_ number: Double) -> String {
        number == number.rounded() && abs(number) < 1e15 ? String(Int64(number)) : String(number)
    }

    /// The number these letters are; "2,5" is one too.
    static func number(_ words: String) -> Double? {
        let plain = words.replacing(",", with: ".")
        guard plain.count(where: { $0 == "." }) <= 1, let number = Double(plain), number.isFinite,
            // Swift reads "0x1F", "1p3" and "inf" too: nobody means a number by those.
            plain.allSatisfy({ $0.isNumber || "+-.eE".contains($0) })
        else { return nil }
        return number
    }

    /// What a number may be that can be read two ways, a thousand times apart: "1,500" is a thousand and
    /// a half to one person, and one and a half to another. nil where parts are written with that very
    /// sign here (`part`), and for any other number. A field of `whole` numbers takes the first alone.
    static func unclear(
        _ words: String, whole: Bool, part: String = Locale.current.decimalSeparator ?? "."
    ) -> ChatFormWrong? {
        guard let parts = words.wholeMatch(of: /([+-]?[1-9]\d{0,2})([.,])(\d{3})/), whole || parts.2 != part else {
            return nil
        }
        let all = String(parts.1 + parts.3)
        return .unclear(all, whole ? nil : shown(number(words) ?? 0).replacing(".", with: part))
    }
}

/// A form as far as it is filled in on this device. What stands in its fields is what is sent, and
/// is there to be seen before; closed, it keeps all of it, also through the app's end.
struct ChatFormFill: Codable, Equatable {
    /// What stands in each field: what was typed, or the ids of what was chosen.
    private(set) var values: [String: [String]]

    init(_ form: ChatForm) {
        values = form.fields.reduce(into: [:]) { if !$1.value.isEmpty { $0[$1.id] = $1.value } }
    }

    /// What is typed in a field, as it stands there.
    subscript(words field: ChatForm.Field) -> String {
        get { values[field.id]?.first ?? "" }
        set { values[field.id] = newValue.isEmpty ? nil : [newValue] }
    }

    subscript(picked field: ChatForm.Field) -> [String] {
        get { values[field.id] ?? [] }
        set { values[field.id] = newValue.isEmpty ? nil : newValue }
    }

    /// A choice of several is taken along, or left out again: they go in the form's order.
    mutating func tick(_ field: ChatForm.Field, _ choice: String) {
        let was = self[picked: field]
        self[picked: field] = field.choices.map(\.id).filter { ($0 == choice) != was.contains($0) }
    }

    /// What there is to send of a field: words without the blanks around them.
    private func given(_ field: ChatForm.Field) -> [String] {
        guard field.kind.written else { return self[picked: field] }
        return ChatAsk.words(self[words: field]).map { [$0] } ?? []
    }

    /// What does not fit in a field as it stands; nil where it does, and where one that may stay
    /// empty is.
    func wrong(_ field: ChatForm.Field) -> ChatFormWrong? {
        let given = given(field)
        guard let one = given.first else {
            // A switch shows how it stands: off is an answer.
            return field.needed && field.kind != .yes ? .needed : nil
        }
        switch field.kind {
        case .number, .whole:
            guard let number = ChatForm.number(one) else { return .noNumber }
            // What the server put in is as it means it.
            if one != field.value.first, let unclear = ChatForm.unclear(one, whole: field.kind == .whole) {
                return unclear
            }
            if field.kind == .whole, number != number.rounded() { return .notWhole }
            if let min = field.min, number < min { return .under(ChatForm.shown(min)) }
            if let max = field.max, number > max { return .over(ChatForm.shown(max)) }
        case .text:
            // As the computer counts them, which is not by what one sees as a letter.
            let letters = one.unicodeScalars.count
            if let least = field.least, letters < least { return .short(least) }
            if let most = field.most, letters > most { return .long(most) }
        case .email:
            if one.wholeMatch(of: /[^\s@]+@[^\s@]+/) == nil { return .noEmail }
        case .address:
            if URL(string: one)?.scheme == nil { return .noAddress }
        case .many:
            if let least = field.least, given.count < least { return .few(least) }
            if let most = field.most, given.count > most { return .many(most) }
        case .yes, .one, .date, .time: break
        }
        return nil
    }

    func fits(_ form: ChatForm) -> Bool { form.fields.allSatisfy { wrong($0) == nil } }

    /// What is sent: each field with its value as its kind has it, and none that was left empty.
    func line(_ form: ChatForm) -> [String: Any] {
        var line = [String: Any]()
        for field in form.fields {
            let given = given(field)
            let one = given.first
            switch field.kind {
            case .yes: if one != nil || field.needed { line[field.id] = one == "true" }
            case .many: if !given.isEmpty || field.needed { line[field.id] = given }
            case .number, .whole:
                if let number = one.flatMap(ChatForm.number) {
                    let whole = number == number.rounded() && abs(number) < 1e15
                    line[field.id] = whole ? Int(number) as Any : number as Any
                }
            case .text, .one, .date, .time, .email, .address: if let one { line[field.id] = one }
            }
        }
        return line
    }
}

/// What does not fit in a field of a form, said under it.
enum ChatFormWrong: Equatable {
    case needed, noNumber, notWhole, noEmail, noAddress
    /// The numbers that it may be, as they are to be written.
    case unclear(String, String?)
    case under(String)
    case over(String)
    /// Letters of a text, and choices of several.
    case short(Int)
    case long(Int)
    case few(Int)
    case many(Int)

    var words: String {
        switch self {
        case .needed: String(localized: "This is needed.")
        case .noNumber: String(localized: "This is no number.")
        case .unclear(let whole, let part?):
            String(localized: "This can be read as \(whole) or as \(part). Write one of them.")
        case .unclear(let whole, nil): String(localized: "Write it as \(whole).")
        case .notWhole: String(localized: "Only a whole number fits here.")
        case .noEmail: String(localized: "This is no email address.")
        case .noAddress: String(localized: "This is no address.")
        case .under(let least): String(localized: "At least \(least).")
        case .over(let most): String(localized: "At most \(most).")
        case .short(let least):
            least == 1 ? String(localized: "At least 1 letter.") : String(localized: "At least \(least) letters.")
        case .long(let most):
            most == 1 ? String(localized: "At most 1 letter.") : String(localized: "At most \(most) letters.")
        case .few(let least): String(localized: "Choose at least \(least).")
        case .many(let most): String(localized: "Choose at most \(most).")
        }
    }
}

/// A day, or a day with a time, as a server wants it written, and as the system's pickers have it.
enum ChatFormDay {
    static func read(_ words: String, time: Bool) -> Date? {
        guard time else {
            return try? Date.ISO8601FormatStyle(timeZone: .current).year().month().day().parse(words)
        }
        return (try? Date.ISO8601FormatStyle(includingFractionalSeconds: true).parse(words))
            ?? (try? Date.ISO8601FormatStyle().parse(words))
    }

    static func written(_ day: Date, time: Bool, zone: TimeZone = .current) -> String {
        guard time else { return day.formatted(Date.ISO8601FormatStyle(timeZone: zone).year().month().day()) }
        return day.formatted(
            Date.ISO8601FormatStyle(timeZone: zone).year().month().day()
                .time(includingFractionalSeconds: false).timeZone(separator: .colon))
    }

    /// What a picker begins with: now, a time to the whole minute.
    static var now: Date {
        Date(timeIntervalSinceReferenceDate: (Date.now.timeIntervalSinceReferenceDate / 60).rounded(.down) * 60)
    }
}

/// The page that a server asks to be opened, as to sign in to it. Only one of the web, by the rules
/// of any link that is pressed: the rest is shown, and leads nowhere. The page of the agent's own
/// sign-in is one, too, with a code to type there (0.57).
struct ChatFormLink: Equatable {
    let title: String
    let server: String
    /// The code of the agent's own sign-in; none of a server's page.
    let types: String?
    /// The address whole, to be read before.
    let whole: String
    /// Where it leads, in its plain letters: one that only looks like another shows as what it is.
    let host: String?
    let url: URL?

    init?(_ item: ChatItem) {
        guard item["of"]?.string == "link" else { return nil }
        title = ChatAsk.words(item["title"]?.string).map { ChatVisible.text($0) } ?? ""
        server = ChatAsk.words(item["server"]?.string).map { ChatVisible.text($0) } ?? ""
        types = item["signs"].flatMap { _ in ChatAsk.words(item["types"]?.string).map { ChatVisible.text($0) } }
        let given = item["url"]?.string ?? ""
        url = WebAddress(given)?.url
        host = url.flatMap { url in url.host(percentEncoded: true).map { $0 + (url.port.map { ":\($0)" } ?? "") } }
        whole = ChatVisible.text(url?.absoluteString ?? String(given.prefix(2000)))
    }
}
