import MoonshipBridge

/// The turns of a conversation as its person sees them. Those the agent began by itself, because work that one
/// above had left going came back, are one with that turn, as their program tells (`joins`, 0.51): one line over
/// all of them, which opens and folds them together. And under a message that was sent into the work, what
/// followed it folds by itself (`parts`).
struct ChatTogether {
    /// What the agent did from a message on, to the next one or to the end.
    struct Went: Equatable {
        let ms: Int?
        let steps, failed: Int
    }

    /// Of each turn that is held the first held of those it is one with: itself, where it stands alone.
    private(set) var first = [String: String]()
    /// All of them, in their order, by that first one.
    private(set) var parts = [String: [ChatItem]]()
    /// The notes that say why one of them began, each with the turn it is about.
    private(set) var whys = [String: String]()
    /// What followed each message sent into their work, by that message.
    private(set) var went = [String: Went]()
    /// The message that an item came after there.
    private(set) var after = [String: String]()
    /// Those under which another conversation begins, and of these the ones that were told as one with turns of it.
    private var left = Set<String>()
    private var parted = Set<String>()

    /// Before the id of such a message: that what followed it stands open.
    static let part = "went-"

    /// Of the items of a conversation without those inside of a step.
    init(_ items: [ChatItem]) {
        var named = [String: String](), above = [String: String]()
        var why = [String]()
        for item in items {
            switch item.kind {
            case "turn":
                let joins = item["joins"]?.string
                let group = joins ?? item.id
                let first = named[group] ?? item.id
                if let above = above[group] { parted.insert(above) }
                (named[group], self.first[item.id]) = (first, first)
                parts[first, default: []].append(item)
                if joins != nil { for note in why { whys[note] = item.id } }
                why = []
            case "note" where Self.isWhy(item): why.append(item.id)
            // What is above is not in the agent's mind any more: nothing it does from here on belongs to that.
            case "note" where Self.isAnother(item):
                left.formUnion(named.values)
                above.merge(named) { $1 }
                (named, why) = ([:], [])
            case "user" where item.state != "waiting": why = []
            default: break
            }
        }
        for turns in parts.values {
            for one in turns[0]["whole"]?["parts"]?.array ?? turns.flatMap({ $0["parts"]?.array ?? [] }) {
                guard let from = one["from"]?.string else { continue }
                went[from] = Went(ms: one["ms"]?.int, steps: one["steps"]?.int ?? 0, failed: one["failed"]?.int ?? 0)
            }
        }
        guard !went.isEmpty else { return }
        var now = [String: String]()
        for item in items {
            guard let turn = item.turn ?? whys[item.id], let first = first[turn] else { continue }
            if went[item.id] != nil { now[first] = item.id } else if let from = now[first] { after[item.id] = from }
        }
    }

    /// Whether a note says for what a turn began that no message began.
    static func isWhy(_ item: ChatItem) -> Bool { item.kind == "note" && item["of"]?.string == "why" && item.turn == nil }

    /// Whether a note is the line under which another conversation begins, or one of before goes on, in the same
    /// chat.
    static func isAnother(_ item: ChatItem) -> Bool {
        item.kind == "note" && ["new", "other"].contains(item["of"]?.string ?? "")
    }

    /// What the items of a turn fold with: one that is over by the first of those it is one with, one that runs
    /// by itself.
    func unit(_ turn: ChatItem) -> String { turn["end"] == nil ? turn.id : first[turn.id] ?? turn.id }

    /// All that are one with a turn, by the one it goes by.
    func turns(_ first: String) -> [ChatItem] { parts[first] ?? [] }

    /// All that are one with a turn, itself among them.
    static func all(with turn: String, in items: [ChatItem]) -> [String] {
        let together = Self(items.filter { $0.kind == "turn" || isAnother($0) })
        return together.first[turn].map { together.turns($0).map(\.id) } ?? [turn]
    }

    /// What has to be open for an item of a turn that is over to be in sight: the turn, and what followed the
    /// message sent into it that it came after.
    static func opens(_ item: String, of turn: String, in items: [ChatItem]) -> Set<String> {
        let after = Self(items.filter { $0["in"] == nil }).after[item]
        return after.map { [turn, part + $0] } ?? [turn]
    }

    /// Whether they are not over for their person: another goes on with them now, or work they left going will
    /// have the agent go on.
    func goesOn(_ first: String) -> Bool {
        let turns = turns(first)
        guard let begins = turns.first, begins["end"] != nil else { return false }
        return begins["waits"] != nil && !left.contains(first) || turns.last?["end"] == nil
    }

    /// What the line over all of them says, as of one turn: how it ended and how long it took, how many steps
    /// those that are over had, and how many of these are wrong still. `left`: of a turn told folded how many it
    /// has; `held`: those that are here of one.
    func head(
        _ turn: ChatItem, left: [String: Int], held: (String) -> [ChatItem]
    ) -> (turn: ChatItem, steps: Int, failed: Int) {
        let over = (parts[turn.id] ?? []).filter { $0["end"] != nil }
        guard !over.isEmpty else { return (turn, held(turn.id).count, 0) }
        // As the program sums them up, unless one is over that this does not count yet, or it counts some that are
        // of another conversation.
        let whole = turn["whole"].flatMap { $0["turns"]?.int ?? 0 >= over.count && !parted.contains(turn.id) ? $0 : nil }
        let steps = whole?["steps"]?.int ?? over.reduce(0) { $0 + ($1["steps"]?.int ?? left[$1.id] ?? held($1.id).count) }
        let failed =
            if let whole, whole["steps"] != nil {
                whole["failed"]?.int ?? 0
            } else if over.allSatisfy({ $0["steps"] != nil }) {
                over.reduce(0) { $0 + ($1["failed"]?.int ?? 0) }
            } else {
                ChatWork.failed(over.flatMap { held($0.id) })
            }
        let goes = goesOn(turn.id)
        guard over.count > 1 || whole != nil || goes else { return (turn, steps, failed) }
        var head = turn
        for name in ["end", "by"] { head.fields[name] = over.last?[name] }
        head.fields["ms"] = whole?["ms"] ?? Self.took(over)
        if goes { head.fields["goes"] = .bool(true) }
        return (head, steps, failed)
    }

    /// From where the first of them began to where the last ended.
    private static func took(_ turns: [ChatItem]) -> ChatValue? {
        guard turns.count > 1 else { return turns.first?["ms"] }
        if let first = turns.first?["began"]?.number, first > 0, let last = turns.last, let began = last["began"]?.number,
            let ms = last["ms"]?.number, began + ms >= first
        {
            return .number(began + ms - first)
        }
        let all = turns.compactMap { $0["ms"]?.number }
        return all.isEmpty ? nil : .number(all.reduce(0, +))
    }

    /// The one of them that tells what ran in all, as it is told once under them: the last that says how tests, a
    /// build or checks went, which was before the last change where files changed after it; else the last that
    /// tells anything.
    func ran(_ first: String) -> ChatItem? {
        let turns = turns(first).filter { $0["end"] != nil }
        let told = turns.filter(ChatRan.told)
        let quiet: Set = ["untested", "commands", "pictures", "answers"]
        guard var turn = told.last(where: { !quiet.contains($0["ran"]?["line"]?.string ?? "") }) ?? told.last else { return nil }
        guard let at = turns.lastIndex(where: { $0.id == turn.id }), turns[(at + 1)...].contains(where: { $0.changed.files > 0 }),
            var ran = turn["ran"]?.object, let line = ran["line"]?.string, ["passed", "failed"].contains(line)
        else { return turn }
        (ran["line"], ran["was"]) = (.string("stale"), .string(line))
        turn.fields["ran"] = .object(ran)
        return turn
    }
}
