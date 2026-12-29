import Foundation

/// What an alert can be about, in the order the phone lists it.
enum AlertKind: String, Codable, CaseIterable, Identifiable, Sendable {
    case asks, done, failed, limit, checks, tasks, renewed, resets
    var id: Self { self }

    /// On until the person says otherwise.
    static let first: Set<AlertKind> = [.asks, .done, .failed, .limit]
}

/// What a computer says in a box. A member that does not read is not there,
/// and one of a later Moonship is left alone.
struct AlertNews: Equatable, Sendable, Decodable {
    enum What: String, Sendable { case notice, answered, test, renew }

    /// nil: a word of a later Moonship, shown by its title and words.
    let what: What?
    let number: UInt64?
    let kind: AlertKind?
    /// Of a question: that it is one for an approval.
    let approval: Bool
    let agent, title, project, row, words: String
    let terminal: UInt32?
    /// The Keeper that counts its Terminals.
    let keeper: Data?
    /// How many other conversations wait for an answer there.
    let more: Int

    private enum Key: String, CodingKey {
        case what, number, kind, why, agent, title, project, row, words, terminal, keeper, more
    }

    init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        func read<T: Decodable>(_ key: Key) -> T? { (try? c.decodeIfPresent(T.self, forKey: key)) ?? nil }
        func text(_ key: Key) -> String { read(key) ?? "" }
        what = What(rawValue: text(.what))
        number = read(.number)
        kind = AlertKind(rawValue: text(.kind))
        approval = text(.why) == "permission"
        (agent, title, project) = (text(.agent), text(.title), text(.project))
        (row, words) = (text(.row), text(.words))
        terminal = read(.terminal).flatMap { $0 == 0 ? nil : $0 }
        keeper = read(.keeper)
        more = max(0, read(.more) ?? 0)
    }
}

/// Where a press on an alert leads. It names its computer by this phone's
/// own number for it, which nobody else knows.
struct AlertTarget: Codable, Hashable, Sendable {
    /// What an alert carries it under.
    static let name = "alert"

    let computer: UUID
    let what: String
    var number: UInt64?
    var terminal: UInt32?
    var keeper: Data?

    init(_ news: AlertNews, on computer: UUID) {
        self.computer = computer
        what = news.what?.rawValue ?? ""
        (number, terminal, keeper) = (news.number, news.terminal, news.keeper)
    }

    /// From what an alert carries; nil where it carries none.
    init?(_ carried: [AnyHashable: Any]) {
        guard let data = carried[Self.name] as? Data,
            let target = try? JSONDecoder().decode(AlertTarget.self, from: data)
        else { return nil }
        self = target
    }

    var carried: [AnyHashable: Any] { (try? JSONEncoder().encode(self)).map { [Self.name: $0] } ?? [:] }
}
