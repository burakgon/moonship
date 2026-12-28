import Foundation
import MoonshipBridge

/// What an agent does between two things it says: steps one after the other, with no word among them. What is over
/// of that is one line, and here is what the line says; and the edits of one file among them are one row.
extension ChatWork {
    /// A kind of step, in the words of a line that stands for several.
    private enum Deed: Equatable {
        case edit, run, agent, read, search, fetch
        /// A tool of a server, by the server's name.
        case tool(String)
        case other

        init(_ step: ChatItem) {
            switch step["verb"]?.string {
            case "edit": self = .edit
            case "run": self = .run
            case "agent": self = .agent
            case "read": self = .read
            case "search": self = .search
            case "fetch": self = .fetch
            case "tool":
                let what = step["what"]?.string ?? ""
                self = what.range(of: " · ").map { .tool(ReviewSource.visible(String(what[..<$0.lowerBound]))) } ?? .other
            default: self = .other
            }
        }

        /// What was done comes before what was only looked at.
        var place: Int {
            switch self {
            case .edit, .run, .agent: 0
            case .read, .search, .fetch, .tool: 1
            case .other: 2
            }
        }
    }

    /// What such a line says of the steps of one kind.
    private struct Deeds {
        let kind: Deed
        /// How many were done, and to which files; and the same of those that came to nothing: they failed, or
        /// were not allowed.
        var done = 0, tried = 0
        var files = [String](), missed = [String]()

        init(_ kind: Deed) { self.kind = kind }

        mutating func add(_ step: ChatItem) {
            let came = !["failed", "refused"].contains(step.state ?? "") || step["exit"]?.number != nil
            if came { done += 1 } else { tried += 1 }
            guard kind == .edit || kind == .read else { return }
            for name in step.names {
                if came, !files.contains(name) { files.append(name) }
                if !came, !missed.contains(name) { missed.append(name) }
            }
        }

        /// "edited cache.ts", "tried to read 2 files"; and what in it is a name, which stays as it is written.
        var words: (said: String, name: String?) {
            let only = done == 0
            let (count, files) = only ? (tried, missed) : (done, files)
            let n = max(files.count, files.isEmpty ? count : 1)
            let name = files.count == 1 ? ChatTurnChange.named(files[0]) : nil
            func says(_ one: @autoclosure () -> String, _ many: @autoclosure () -> String) -> (String, String?) {
                (n == 1 ? one() : many(), nil)
            }
            return switch kind {
            case .edit where only:
                name.map { (String(localized: "tried to edit \($0)"), $0) }
                    ?? says(String(localized: "tried to edit 1 file"), String(localized: "tried to edit \(n) files"))
            case .edit:
                name.map { (String(localized: "edited \($0)"), $0) }
                    ?? says(String(localized: "edited 1 file"), String(localized: "edited \(n) files"))
            case .read where only:
                name.map { (String(localized: "tried to read \($0)"), $0) }
                    ?? says(String(localized: "tried to read 1 file"), String(localized: "tried to read \(n) files"))
            case .read:
                name.map { (String(localized: "read \($0)"), $0) }
                    ?? says(String(localized: "read 1 file"), String(localized: "read \(n) files"))
            case .run where only:
                says(String(localized: "tried to run 1 command"), String(localized: "tried to run \(n) commands"))
            case .run: says(String(localized: "ran 1 command"), String(localized: "ran \(n) commands"))
            case .agent where only:
                says(String(localized: "tried to run 1 sub-agent"), String(localized: "tried to run \(n) sub-agents"))
            case .agent: says(String(localized: "ran 1 sub-agent"), String(localized: "ran \(n) sub-agents"))
            case .search where only: (String(localized: "tried to search"), nil)
            case .search: says(String(localized: "searched once"), String(localized: "searched \(n) times"))
            case .fetch where only:
                says(String(localized: "tried to fetch 1 page"), String(localized: "tried to fetch \(n) pages"))
            case .fetch: says(String(localized: "fetched 1 page"), String(localized: "fetched \(n) pages"))
            case .tool(let server) where only: (String(localized: "tried to use \(server)"), server)
            case .tool(let server):
                (n == 1 ? String(localized: "used \(server)") : String(localized: "used \(server) \(n) times"), server)
            case .other: (ChatTime.steps(n), nil)
            }
        }
    }

    /// What was done in these steps, in words: the two kinds that say most, what was done before what was only looked
    /// at, each in the order it began, then how many others there were. A file read or edited more than once is one
    /// file, and one alone is named. One thing alone goes by its own words. Thoughts are told where there is nothing
    /// else.
    static func summary(_ steps: [ChatItem]) -> String {
        let did = joined(steps.filter { $0.kind == "step" })
        if did.count == 1 { return own(did[0]) }
        guard !did.isEmpty else {
            let thoughts = steps.count { $0.kind == "thought" }
            return thoughts > 1 ? String(localized: "Thought \(thoughts) times") : String(localized: "Thought")
        }
        var kinds = [Deeds]()
        for step in did {
            let kind = Deed(step)
            let at = kinds.firstIndex { $0.kind == kind } ?? kinds.endIndex
            if at == kinds.endIndex { kinds.append(Deeds(kind)) }
            kinds[at].add(step)
        }
        let most = kinds.indices.filter { kinds[$0].kind.place < 2 }
            .sorted { (kinds[$0].kind.place, $0) < (kinds[$1].kind.place, $1) }.prefix(2).sorted()
        let rest = kinds.indices.filter { !most.contains($0) }.reduce(0) { $0 + kinds[$1].done + kinds[$1].tried }
        var said = most.map { kinds[$0].words }
        if rest > 0 {
            said.append(
                said.isEmpty
                    ? (ChatTime.steps(rest), nil)
                    : (rest == 1 ? String(localized: "1 other step") : String(localized: "\(rest) other steps"), nil))
        }
        let all = said.map(\.said).joined(separator: ", ")
        // A name is written as it is, also where a language has it first.
        if let name = said.first?.name, all.hasPrefix(name) { return all }
        return all.prefix(1).uppercased() + all.dropFirst()
    }

    /// One step, as its own line says it.
    private static func own(_ step: ChatItem) -> String {
        if let about = step.about { return about }
        let what = step["short"]?.string ?? step["what"]?.string ?? ""
        let line = what.split(whereSeparator: \.isNewline).first.map(String.init) ?? ""
        let words = [ChatWords.local(step["title"]?.string ?? ""), ReviewSource.visible(line), step.times.map(times) ?? ""]
        return words.filter { !$0.isEmpty }.joined(separator: " ")
    }

    /// "4 times", of what was done so often.
    static func times(_ count: Int) -> String { String(localized: "\(count) times") }

    /// The same steps, but for one row of all edits of a file that came one after the other, with what they all come
    /// to, as their program sums that up (`again`, 0.51). It stands where the first of them stood, by whose id it goes.
    static func joined(_ steps: [ChatItem]) -> [ChatItem] {
        func first(_ step: ChatItem) -> String? { step["again"]?["of"]?.string }
        var last = [String: ChatItem]()
        for step in steps where step.well { if let of = first(step) { last[of] = step } }
        guard !last.isEmpty else { return steps }
        var rows = [(step: ChatItem, edits: [ChatItem])]()
        var places = [String: Int]()
        for step in steps {
            let of = first(step) ?? step.id
            guard step.well, last[of] != nil else {
                rows.append((step, []))
                continue
            }
            if let at = places[of] {
                rows[at].edits.append(step)
            } else {
                places[of] = rows.count
                rows.append((step, [step]))
            }
        }
        let own = Set(rows.lazy.filter(\.edits.isEmpty).map(\.step.id))
        return rows.map { row in
            guard !row.edits.isEmpty, let of = first(row.edits[row.edits.count - 1]), let sum = last[of]?["again"] else { return row.step }
            var fields = last[of]?.fields ?? [:]
            fields["id"] = .string(own.contains(of) ? row.step.id : of)
            fields["at"] = .number(row.step.at)
            for name in ["add", "del", "times"] { fields[name] = sum[name] }
            fields["edits"] = .array(row.edits.map { .string($0.id) })
            for name in ["again", "diff"] { fields[name] = nil }
            // What the first is called, where all are called so.
            if row.edits.contains(where: { $0["title"] != row.step["title"] }) { fields["title"] = .string("Edited") }
            return ChatItem(.object(fields)) ?? row.step
        }
    }

    // MARK: Sub-agents

    /// So many of more than one more stand under the line of several while they work.
    static let seen = 5

    static func works(_ agents: [ChatItem]) -> Bool { agents.contains { $0.state == "doing" } }

    /// Of many sub-agents those that say most: who asks, who works, who failed, then the others; each stays where it
    /// began. One more than those is no line of its own.
    static func first(_ agents: [ChatItem], asks: (ChatItem) -> Bool) -> [ChatItem] {
        guard agents.count > seen + 1 else { return agents }
        func rank(_ agent: ChatItem) -> Int {
            asks(agent) ? 0 : agent.state == "doing" ? 1 : agent.state == "failed" ? 2 : 3
        }
        let ranks = agents.map(rank)
        let most = Set(agents.indices.sorted { (ranks[$0], $0) < (ranks[$1], $1) }.prefix(seen))
        return agents.indices.filter(most.contains).map { agents[$0] }
    }

    /// "1 done, 3 working": how several sub-agents stand; nothing where that is said by their sign, of all of them.
    static func stand(_ agents: [ChatItem]) -> String {
        func count(_ state: String) -> Int { agents.count { $0.state == state } }
        let (done, works, failed, stopped, refused) =
            (count("done"), count("doing"), count("failed"), count("stopped"), count("refused"))
        if done == agents.count || works == agents.count { return "" }
        return [
            done > 0 ? String(localized: "\(done) done") : nil,
            works > 0 ? String(localized: "\(works) working") : nil,
            failed > 0 ? Self.failed(count: failed) : nil,
            stopped > 0 ? String(localized: "\(stopped) stopped") : nil,
            refused > 0 ? String(localized: "\(refused) not allowed") : nil,
        ].compactMap(\.self).joined(separator: ", ")
    }
}

extension ChatItem {
    /// How often a file was edited, and by which steps, where one row stands for all of them.
    var times: Int? { self["edits"] == nil ? nil : self["times"]?.int }
    var edits: [String] { self["edits"]?.strings ?? [] }
}
