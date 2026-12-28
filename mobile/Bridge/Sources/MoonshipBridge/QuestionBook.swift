import Foundation

/// Where a person is in an agent's question: which of its questions is in
/// front, what is chosen, and the words of their own for each. Those are the
/// answer, or on a card that takes notes (0.51) go beside the one choice made.
public struct QuestionDraft: Codable, Equatable, Sendable {
    public var index = 0
    public var chosen: [String: [String]] = [:]
    public var own: [String: String] = [:]
    /// The files chosen for each, by the ids they have on this phone.
    public var files: [String: [UUID]] = [:]
    /// Those the person passed over: they are not come back to by themselves.
    public var skipped: Set<String> = []

    public init(
        index: Int = 0, chosen: [String: [String]] = [:], own: [String: String] = [:], files: [String: [UUID]] = [:],
        skipped: Set<String> = []
    ) {
        self.index = index
        self.chosen = chosen
        self.own = own
        self.files = files
        self.skipped = skipped
    }

    /// One kept by an app of before 0.51 has neither files nor what was passed over.
    public init(from decoder: any Decoder) throws {
        let kept = try decoder.container(keyedBy: CodingKeys.self)
        index = try kept.decode(Int.self, forKey: .index)
        chosen = try kept.decode([String: [String]].self, forKey: .chosen)
        own = try kept.decode([String: String].self, forKey: .own)
        files = try kept.decodeIfPresent([String: [UUID]].self, forKey: .files) ?? [:]
        skipped = try kept.decodeIfPresent(Set<String>.self, forKey: .skipped) ?? []
    }

    /// Whether something was given for one of them.
    public func answers(_ question: String) -> Bool {
        chosen[question]?.isEmpty == false || files[question]?.isEmpty == false
            || own[question]?.contains { !$0.isWhitespace } == true
    }

    /// Nothing chosen and nothing written.
    public var isEmpty: Bool {
        chosen.values.allSatisfy(\.isEmpty) && ownWords.isEmpty && files.values.allSatisfy(\.isEmpty)
    }

    /// The words of one's own, each question's, as the field takes them.
    public var ownWords: String {
        own.keys.sorted().compactMap { key in
            let words = (own[key] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            return words.isEmpty ? nil : words
        }
        .joined(separator: "\n\n")
    }
}

/// What a person chose and wrote for an agent's question stays with that
/// question for as long as it is asked, whatever its id (0.31, as the
/// window's 0.30.2, `talk/answers.rs`). The same question asked again, its
/// words and choices the same, takes up all of it; one that was answered is
/// never carried nor kept; one that really went leaves its words in the
/// chat's field, and taken up again takes them back out, never twice.
/// Kept with the conversation on the phone, not with a view.
public struct QuestionBook: Codable, Equatable, Sendable {
    /// What the field says of words it was given from a question that went.
    public static let moved = "The question went before it was answered: what you wrote for it is in the field."
    /// What a question says that is answered while the agent does not ask it.
    public static let lingers =
        "The agent is not asking this right now. Answer once it asks again; what you chose and wrote stays."
    /// How long a question no longer told stays in sight, in seconds.
    public static let linger: Double = 3
    static let leftMost = 8

    public struct Moved: Codable, Equatable, Sendable {
        public let before, after: String
    }

    /// A question that went with what was chosen and written for it.
    public struct Left: Codable, Equatable, Sendable {
        public let print: String
        public var draft: QuestionDraft
        public let moved: Moved?
    }

    /// The question followed now, by its id and what makes it the same.
    public private(set) var ask: String?
    public private(set) var print: String?
    public var draft = QuestionDraft()
    public private(set) var left: [Left] = []
    /// Its answer is on its way: what was written for it is with the chat,
    /// and nowhere else unless it is not taken (`unsent`). Not kept: one that
    /// was on its way as the app closed may never have gone.
    public private(set) var sent = false

    private enum CodingKeys: CodingKey { case ask, print, draft, left }

    public init() {}

    /// What makes a question card the same one: what it asks and offers,
    /// not its id. Nil for a card that is no question.
    public static func print(_ item: ChatItem) -> String? {
        guard item["of"]?.string == "choose" else { return nil }
        let questions: [[String: Any]] = (item["questions"]?.array ?? []).map { question in
            let choices: [[String: String]] = (question["choices"]?.array ?? []).map { choice in
                ["id": choice["id"]?.string ?? "", "name": choice["name"]?.string ?? ""]
            }
            return [
                "title": question["title"]?.string ?? "", "own": question["own"]?.bool ?? false,
                "many": question["many"]?.bool ?? false, "choices": choices,
            ]
        }
        let whole: [String: Any] = ["title": item["title"]?.string ?? "", "questions": questions]
        guard let data = try? JSONSerialization.data(withJSONObject: whole, options: [.sortedKeys]) else { return nil }
        return String(decoding: data, as: UTF8.self)
    }

    /// The question asked now. The same question as the one followed goes
    /// on with all of it; else the one followed is left (its words into
    /// the field), and one asked again that went before is taken up, its
    /// words taken back out of the field where it stands as they were put.
    /// The field as it is after.
    public mutating func asked(id: String, print: String, field: String) -> String {
        if ask == id { return field }
        if ask != nil, !sent, self.print == print {
            ask = id
            return field
        }
        var field = field
        if ask != nil { field = leave(field: field).field }
        if let at = left.firstIndex(where: { $0.print == print }) {
            var taken = left.remove(at: at)
            if let moved = taken.moved {
                if field == moved.after {
                    field = moved.before
                } else {
                    // The field was written on since: the words stay there
                    // alone, never in two places to be said twice.
                    (taken.draft.own, taken.draft.files) = ([:], [:])
                }
            }
            draft = taken.draft
        } else {
            draft = QuestionDraft()
        }
        ask = id
        self.print = print
        return field
    }

    /// The question followed really went, not answered: kept with what was
    /// chosen, its own words after what stands in the field. The field as
    /// it is after, and whether words went into it.
    @discardableResult
    public mutating func leave(field: String) -> (field: String, moved: Bool) {
        guard ask != nil, let print else { return (field, false) }
        if sent {
            clear()
            return (field, false)
        }
        let next = Self.put(draft.ownWords, after: field)
        // Its files stand in the field then as its words do, also without any.
        let moves = next.moved || draft.files.values.contains { !$0.isEmpty }
        left.removeAll { $0.print == print }
        if left.count >= Self.leftMost { left.removeFirst() }
        left.append(Left(print: print, draft: draft, moved: moves ? Moved(before: field, after: next.field) : nil))
        clear()
        return next
    }

    /// The answer to the question followed is on its way.
    public mutating func sent(_ id: String) { if ask == id { sent = true } }

    /// The answer to `id` was not taken. The question still followed has all
    /// that was chosen and written for it. Where it went meanwhile, one's own
    /// words of what was `given` go after what stands in the field.
    public mutating func unsent(
        _ id: String, _ given: QuestionDraft, field: String
    ) -> (field: String, moved: Bool) {
        guard ask == id else { return Self.put(given.ownWords, after: field) }
        sent = false
        return (field, false)
    }

    /// The chat told `item` as answered: it is neither carried nor kept.
    /// Words of one's own that are no part of that answer, as where somebody
    /// else gave it, go after what stands in the field.
    public mutating func answered(_ item: ChatItem, field: String) -> (field: String, moved: Bool) {
        let given = item["answer"]?["answers"], notes = item["answer"]?["notes"]
        var own = ask == item.id && !sent ? draft : QuestionDraft()
        own.own = own.own.filter { question, words in
            let words = words.trimmingCharacters(in: .whitespacesAndNewlines)
            return given?[question]?.array?.contains(.string(words)) != true && notes?[question]?.string != words
        }
        answered(print: Self.print(item))
        return Self.put(own.ownWords, after: field)
    }

    private static func put(_ words: String, after field: String) -> (field: String, moved: Bool) {
        guard !words.isEmpty else { return (field, false) }
        let before = String(field.reversed().drop(while: \.isWhitespace).reversed())
        return (before.isEmpty ? words : before + "\n\n" + words, true)
    }

    /// The question was answered, here or elsewhere: nothing of it is
    /// carried nor kept; asked again, it is asked anew.
    public mutating func answered(print: String?) {
        if let print { left.removeAll { $0.print == print } }
        if print == nil || print == self.print { clear() }
    }

    private mutating func clear() {
        ask = nil
        print = nil
        draft = QuestionDraft()
        sent = false
    }
}
