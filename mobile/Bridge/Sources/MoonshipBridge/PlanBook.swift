import Foundation

/// What a person wrote on lines of a plan that an agent asks to start on. It
/// goes with the answer to that plan, a yes too. A plan does not change:
/// another is another text of the chat, and has no notes.
public struct PlanNote: Identifiable, Codable, Equatable, Sendable {
    public enum Fate: Codable, Equatable, Sendable {
        case waits
        case sent(Date)
        /// The agent asked about its plan no more: its words went into the
        /// chat's field.
        case moved
    }

    public let id: UUID
    /// The plan's text, and the card that asks about it, by their ids there.
    public let plan: String
    public var ask: String
    /// Its first line and its last, counted from 1 in that text, and what
    /// they say there.
    public private(set) var from: Int
    public private(set) var to: Int
    public private(set) var lines: [String]
    public var text: String
    public internal(set) var fate = Fate.waits

    /// Nil where the text has no such lines, or a note takes not so many.
    public init?(
        id: UUID = UUID(), on lines: ClosedRange<Int>, of plan: String, saying source: String, asked ask: String,
        text: String = ""
    ) {
        self.id = id
        self.plan = plan
        self.ask = ask
        (from, to, self.lines) = (0, 0, [])
        self.text = text
        guard move(to: lines, of: source) else { return nil }
    }

    /// The same words as another note.
    fileprivate init(anew note: PlanNote) {
        id = UUID()
        (plan, ask, text) = (note.plan, note.ask, note.text)
        (from, to, lines) = (note.from, note.to, note.lines)
    }

    /// The lines one note is on, at most.
    public static let mostLines = 400

    /// It is on other lines of its plan from now on.
    @discardableResult
    public mutating func move(to lines: ClosedRange<Int>, of source: String) -> Bool {
        let all = ChatMarkdown.lines(source)
        guard lines.lowerBound >= 1, lines.upperBound <= all.count, lines.count <= Self.mostLines else { return false }
        (from, to) = (lines.lowerBound, lines.upperBound)
        self.lines = Array(all[from - 1..<to])
        return true
    }

    public var span: ClosedRange<Int> { from...to }
    public var waits: Bool { fate == .waits }
    public var blank: Bool { Self.trimmed(text).isEmpty }

    /// The same for the agent and for a field: its lines by their numbers,
    /// what they say, and the note.
    public var told: String {
        let named = from == to ? "Line \(from)" : "Lines \(from)–\(to)"
        return ([named] + lines.map { Self.trimmed("> " + $0, both: false) } + [Self.trimmed(text)])
            .joined(separator: "\n")
    }

    /// Without the space at its end, and at its start.
    static func trimmed(_ text: String, both: Bool = true) -> String {
        var left = text.unicodeScalars[...]
        while left.last?.properties.isWhitespace == true { left.removeLast() }
        while both, left.first?.properties.isWhitespace == true { left.removeFirst() }
        return String(left)
    }

    // MARK: What goes with an answer

    /// How long all of them are at most, in bytes: what else is said with the
    /// answer is not counted.
    public static let most = 15_872

    /// What an answer to a plan takes along: its notes, in the order of its
    /// lines, and then `words`, what else is said with it. Nil where the
    /// notes are too much for one message; empty where there is nothing.
    public static func message(_ notes: [PlanNote], with words: String = "") -> String? {
        var parts = ordered(notes).enumerated().map { "\($0.offset + 1). " + $0.element.told }
        if !parts.isEmpty { parts.insert("My notes on your plan. The quoted lines are the plan's.", at: 0) }
        guard parts.joined(separator: "\n\n").utf8.count <= most else { return nil }
        let words = trimmed(words)
        return (parts + (words.isEmpty ? [] : [words])).joined(separator: "\n\n")
    }

    /// Whether `words`, those of an answer to a plan, have it among them: it
    /// went with that answer, whichever device gave it.
    public func went(with words: String) -> Bool {
        let told = ". " + told
        var rest = words[...]
        while let found = rest.range(of: told, options: .literal) {
            let after = rest[found.upperBound...].unicodeScalars
            if after.isEmpty || after.starts(with: "\n\n".unicodeScalars) { return true }
            rest = rest[rest.unicodeScalars.index(after: found.lowerBound)...]
        }
        return false
    }

    /// By their first line, their last, and which was written first.
    public static func ordered(_ notes: [PlanNote]) -> [PlanNote] {
        notes.enumerated().sorted {
            ($0.element.from, $0.element.to, $0.offset) < ($1.element.from, $1.element.to, $1.offset)
        }
        .map(\.element)
    }
}

/// The notes on the plans of a conversation. They are kept with it on the
/// phone, and not with a view: no word of one is lost, and none goes twice.
public struct PlanBook: Codable, Equatable, Sendable {
    /// Those that were kept, in the order they were written.
    public private(set) var notes = [PlanNote]()
    /// What is being typed, and was not kept yet.
    public private(set) var typed = [PlanNote]()
    /// What was typed for new lines and put away by the person: it is there
    /// again for the same ones, as long as their plan is asked about.
    public private(set) var left = [PlanNote]()

    /// How many that are done with stay under their plans.
    static let mostDone = 200

    public init() {}

    public func notes(on plan: String) -> [PlanNote] { notes.filter { $0.plan == plan } }
    public func waiting(on plan: String) -> [PlanNote] { notes.filter { $0.plan == plan && $0.waits } }

    /// The cards that something here was written for and did not go with yet,
    /// each with its plan.
    public var asked: [(ask: String, plan: String)] {
        var known = Set<String>()
        return (notes.filter(\.waits) + typed + left).compactMap {
            known.insert($0.ask).inserted ? ($0.ask, $0.plan) : nil
        }
    }

    /// Words that nobody has yet: those that wait and those being typed. What
    /// the person put away is none of them.
    public var holdsWords: Bool { !typed.isEmpty || notes.contains(where: \.waits) }

    // MARK: Writing one

    /// The note that a press on lines of a plan opens: the one that waits on
    /// just these, with what was typed in it and not kept; what was typed for
    /// them before; or a new one.
    public func note(
        on lines: ClosedRange<Int>, of plan: String, saying source: String, asked ask: String
    ) -> PlanNote? {
        func there(_ note: PlanNote) -> Bool { note.plan == plan && note.span == lines }
        if let kept = notes.last(where: { there($0) && $0.waits }) { return editing(kept.id) }
        if var draft = typed.last(where: there) ?? left.last(where: there) {
            draft.ask = ask
            return draft
        }
        return PlanNote(on: lines, of: plan, saying: source, asked: ask)
    }

    /// One that waits, to be changed.
    public func editing(_ id: UUID) -> PlanNote? {
        notes.first { $0.id == id && $0.waits }.map { note in typed.first { $0.id == id } ?? note }
    }

    /// Whether it is one that was kept before.
    public func keeps(_ id: UUID) -> Bool { notes.contains { $0.id == id } }

    /// What it says now, kept with every change.
    public mutating func type(_ note: PlanNote) {
        typed.removeAll { $0.id == note.id }
        left.removeAll { $0.id == note.id }
        if !note.blank, notes.first(where: { $0.id == note.id }) != note { typed.append(note) }
    }

    /// It waits with the others from now on. False where they would be too
    /// much for one message with it: nothing changes then.
    public mutating func keep(_ note: PlanNote) -> Bool {
        var next = self
        next.take(note)
        guard PlanNote.message(next.waiting(on: note.plan)) != nil else { return false }
        self = next
        return true
    }

    private mutating func take(_ note: PlanNote) {
        typed.removeAll { $0.id == note.id }
        left.removeAll { $0.id == note.id }
        guard !note.blank else { return }
        if let at = notes.firstIndex(where: { $0.id == note.id && $0.waits }) {
            notes[at] = note
        } else if let went = notes.first(where: { $0.id == note.id }) {
            // It went meanwhile as it was: what was made of it is another.
            if went.told != note.told { notes.append(PlanNote(anew: note)) }
        } else {
            notes.append(note)
        }
    }

    /// The person puts it away: one that was kept stays as it was.
    public mutating func leave(_ note: PlanNote) {
        type(note)
        guard let at = typed.firstIndex(where: { $0.id == note.id }) else { return }
        let note = typed.remove(at: at)
        if !keeps(note.id) { left.append(note) }
    }

    public mutating func delete(_ id: UUID) {
        notes.removeAll { $0.id == id && $0.waits }
        typed.removeAll { $0.id == id }
        left.removeAll { $0.id == id }
    }

    /// One that was deleted is there again.
    public mutating func restore(_ note: PlanNote) {
        if note.waits, !keeps(note.id) { notes.append(note) }
    }

    // MARK: What came of them

    /// Its plan is asked about again, by another card.
    public mutating func follow(_ ask: String, asked anew: String) {
        func moved(_ notes: [PlanNote]) -> [PlanNote] {
            notes.map { note in
                var note = note
                if note.ask == ask, note.waits { note.ask = anew }
                return note
            }
        }
        (notes, typed, left) = (moved(notes), moved(typed), moved(left))
    }

    /// The card `ask` asks no more: what is being typed for it waits with the
    /// others, however many they are, and what was put away goes.
    public mutating func end(_ ask: String) {
        for note in typed where note.ask == ask { take(note) }
        left.removeAll { $0.ask == ask }
    }

    /// Nobody types any more, as after the app was closed over a note: what
    /// stood in it waits with the others, in sight.
    public mutating func resume() { for note in typed { take(note) } }

    /// Said to the agent: those of `ask` that `words` have among them are sent.
    public mutating func went(with words: String, for ask: String, at time: Date = Date()) {
        for at in notes.indices where notes[at].ask == ask && notes[at].waits && notes[at].went(with: words) {
            notes[at].fate = .sent(time)
        }
        forget()
    }

    /// Those that wait for one of the cards do so no longer: their words, for
    /// the chat's field.
    public mutating func giveUp(_ asks: Set<String>) -> String {
        let gone = notes.indices.filter { notes[$0].waits && asks.contains(notes[$0].ask) }
        let words = PlanNote.ordered(gone.map { notes[$0] }).map(\.told).joined(separator: "\n\n")
        for at in gone { notes[at].fate = .moved }
        forget()
        return words
    }

    private mutating func forget() {
        var over = notes.count { !$0.waits } - Self.mostDone
        guard over > 0 else { return }
        notes.removeAll { note in
            guard over > 0, !note.waits else { return false }
            over -= 1
            return true
        }
    }
}
