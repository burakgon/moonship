import Foundation

/// A row of the list as the computer marks it (0.29): a workspace made for a
/// task, by its id in the projects' catalog, or an agent in a project's own
/// folder, by its Terminal.
public enum MarkedRow: Hashable, Sendable {
    case workspace(String)
    case terminal(TerminalID)

    /// The word the list's requests name it by.
    public var word: String {
        switch self {
        case .workspace(let id): id
        case .terminal(let id): String(id)
        }
    }
}

/// How a row was put away, and when it comes back.
public struct RowMark: Equatable, Sendable {
    public enum Put: Equatable, Sendable {
        /// Among its project's Done rows.
        case done
        /// Out of sight until this second of the computer's clock.
        case snoozed(until: UInt64)
        /// Off the list, kept whole.
        case archived
    }

    public enum Why: UInt32, Sendable {
        case person, merged, untouched, task
    }

    public let put: Put
    /// When it was put away, by the computer's clock.
    public let at: UInt64
    public let why: Why

    public init(put: Put, at: UInt64, why: Why) {
        self.put = put
        self.at = at
        self.why = why
    }

    /// As the wire tells it; nil for a kind this app does not know.
    init?(put: UInt32, until: UInt64, at: UInt64, why: UInt32) {
        switch put {
        case 0: self.put = .done
        case 1: self.put = .snoozed(until: until)
        case 2: self.put = .archived
        default: return nil
        }
        guard let why = Why(rawValue: why) else { return nil }
        self.at = at
        self.why = why
    }
}

/// What the list tells with the Sidebar since 0.29.
public struct ListState: Equatable, Sendable {
    /// Each Terminal in a workspace, with the workspace's id.
    public var workspaces: [TerminalID: String] = [:]
    public var marks: [MarkedRow: RowMark] = [:]
    public var muted: Set<String> = []
    /// The rows looked at lately, and when.
    public var touched: [MarkedRow: UInt64] = [:]
    /// How the notifications changed: a new number asks for them anew.
    public var revision: UInt64 = 0
    public var unread: UInt32 = 0
    /// Each Terminal whose conversation waits for its plan (0.29): told
    /// only while its Status is the error a reader of before shows.
    public var plans: [TerminalID: PlanStop] = [:]
    /// The awake flag told again at its end; nil where it was not.
    public var awake: Bool?
    /// When a person last wrote in all of it, also where that was long ago
    /// (0.50); nil from a computer that does not tell it.
    public var wrote: WroteTimes?
    public init() {}
}

/// When a person last wrote somewhere or began it, and when they last looked
/// at it, in seconds since 1970 by the clock of the computer that tells it: 0
/// where it does not know.
public struct Wrote: Hashable, Sendable, Codable {
    public let wrote, looked: UInt64
    public init(wrote: UInt64, looked: UInt64) { (self.wrote, self.looked) = (wrote, looked) }
    /// Of two that are told of one thing the later ones.
    public func or(later other: Self) -> Self { Self(wrote: max(wrote, other.wrote), looked: max(looked, other.looked)) }
}

/// ``Wrote`` of what the list has of a computer: each workspace, each agent by
/// its Terminal, and each project by its folder, where "" is all that is in no
/// project there.
public struct WroteTimes: Equatable, Sendable {
    public var rows: [MarkedRow: Wrote]
    public var projects: [String: Wrote]
    public init(rows: [MarkedRow: Wrote] = [:], projects: [String: Wrote] = [:]) {
        (self.rows, self.projects) = (rows, projects)
    }
}

/// A conversation whose turn its agent's plan stopped: it waits for its
/// plan, and is no failure (`plan_stop.rs`). One fact, told in the Sidebar
/// answer and in a chat's state, in the same words everywhere.
public struct PlanStop: Equatable, Sendable {
    public enum Case: String, Sendable, CaseIterable {
        /// It goes on by itself at the reset.
        case goesOn = "goes-on"
        /// Used up until the reset, and nothing set to go on then.
        case usedUp = "used-up"
        /// Never told: one used up whose reset passed.
        case anew
        /// The reset its agent named had passed when the turn stopped.
        case passed
        /// It will not go on: the Terminal could not be read back.
        case willNotTerminal = "will-not-terminal"
        /// It will not go on: which conversation the chat holds is not known.
        case willNotConversation = "will-not-conversation"
    }

    public let `case`: Case
    /// When its plan starts anew, or when it goes on, in seconds since 1970
    /// by the clock of the computer that told it.
    public let until: UInt64?
    /// What its limit is called: "5-hour limit", "weekly limit".
    public let limit: String

    public init(case: Case, until: UInt64?, limit: String) {
        self.case = `case`
        self.until = until.flatMap { $0 > 0 ? $0 : nil }
        self.limit = Self.called(limit)
    }

    /// What one is called that has no name of its own.
    public static let unnamed = "usage limit"

    /// The name of a limit as told, at most 48 bytes, else "usage limit".
    static func called(_ name: String) -> String {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty, !name.unicodeScalars.contains(where: { $0.properties.generalCategory == .control }) else {
            return unnamed
        }
        var cut = String.UnicodeScalarView()
        var bytes = 0
        for scalar in name.unicodeScalars {
            bytes += String(scalar).utf8.count
            guard bytes <= 48 else { break }
            cut.append(scalar)
        }
        return String(cut)
    }

    /// As a chat's state tells it (`planStop`, its time in ms); of a chat's
    /// program of before, made of what it told (`usedUp`, `goOn`).
    public init?(state: [String: ChatValue]) {
        if let told = state["planStop"], let word = told["case"]?.string {
            guard let known = Case(rawValue: word) else { return nil }
            self.init(case: known, until: Self.seconds(told["until"]?.number), limit: told["limit"]?.string ?? "")
            return
        }
        let used = state["usedUp"].flatMap { $0.object == nil ? nil : $0 }
        let goingAt = state["goOn"]?["at"]?.number
        guard used != nil || goingAt != nil else { return nil }
        let until = Self.seconds(used?["until"]?.number)
        let going = Self.seconds(goingAt)
        let known: Case =
            switch (used?["missed"]?.string, used?["passed"]?.bool == true, going) {
            case ("terminal"?, _, _): .willNotTerminal
            case (.some(_), _, _): .willNotConversation
            case (nil, true, _): .passed
            case (nil, false, .some(_)): .goesOn
            case (nil, false, nil): .usedUp
            }
        self.init(case: known, until: known == .goesOn ? going : until ?? going, limit: "")
    }

    /// The limit that stopped a turn, as its note tells it (`failure`, 0.51).
    public init(failure told: ChatValue) {
        self.init(case: .usedUp, until: Self.seconds(told["until"]?.number), limit: told["name"]?.string ?? "")
    }

    private static func seconds(_ ms: Double?) -> UInt64? {
        guard let ms, ms.isFinite, ms > 0, ms < 1e15 else { return nil }
        return UInt64(ms / 1000)
    }

    /// Its way at `now`: one used up started anew once its reset passed.
    public func caseAt(_ now: UInt64) -> Case {
        if self.case == .usedUp, let until, until <= now { return .anew }
        return self.case
    }

    /// Whether nothing goes on without the person at `now`.
    public func needsYou(_ now: UInt64) -> Bool {
        switch caseAt(now) {
        case .goesOn: false
        case .usedUp: until == nil
        case .anew, .passed, .willNotTerminal, .willNotConversation: true
        }
    }
}

/// One entry of the bell's list, as the computer keeps it.
public struct ListNotice: Identifiable, Equatable, Sendable, Decodable {
    /// `renewed` and `resets` since 0.31: a limit that ran out renewed, and
    /// a banked reset in its last day.
    public enum Kind: String, Sendable { case done, asks, failed, checks, tasks, limit, renewed, resets }
    public let number: UInt64
    public let kind: Kind?
    public let title, body, workspace, link, about: String
    public let terminal: TerminalID
    /// Milliseconds or seconds since 1970, as the computer counts them.
    public let at: Double
    public let read: Bool
    public var id: UInt64 { number }

    private enum Key: String, CodingKey { case number, kind, title, body, workspace, terminal, link, about, at, read }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        func text(_ key: Key) -> String {
            let value = (try? c.decodeIfPresent(String.self, forKey: key)) ?? ""
            return String(value.prefix(2000))
        }
        number = try c.decode(UInt64.self, forKey: .number)
        kind = text(.kind).isEmpty ? nil : Kind(rawValue: text(.kind))
        title = text(.title)
        body = text(.body)
        workspace = text(.workspace)
        link = text(.link)
        about = text(.about)
        terminal = (try? c.decodeIfPresent(TerminalID.self, forKey: .terminal)) ?? 0
        at = (try? c.decodeIfPresent(Double.self, forKey: .at)) ?? 0
        read = (try? c.decodeIfPresent(Bool.self, forKey: .read)) ?? true
    }

    /// A page of `link` only where it is the web's.
    public var page: URL? {
        guard link.hasPrefix("https://") || link.hasPrefix("http://") else { return nil }
        return URL(string: link)
    }
}

/// The bell's list: newest first.
public struct ListNotices: Equatable, Sendable, Decodable {
    public let unread: UInt32
    public let revision: UInt64
    public let notifications: [ListNotice]

    private enum Key: String, CodingKey { case unread, revision, notifications }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        unread = (try? c.decodeIfPresent(UInt32.self, forKey: .unread)) ?? 0
        revision = (try? c.decodeIfPresent(UInt64.self, forKey: .revision)) ?? 0
        notifications = Array(((try? c.decodeIfPresent(Lossy<ListNotice>.self, forKey: .notifications))?.items ?? []).prefix(300))
    }

    /// The list from the computer's answer; nil where it is none.
    public static func reading(_ text: String) -> ListNotices? {
        try? JSONDecoder().decode(ListNotices.self, from: Data(text.utf8))
    }
}

/// What a request of the list answered: `{"done":true}` where it did what
/// was asked, `false` where there was nothing to do.
public enum ListAnswer {
    public static func done(_ text: String) -> Bool? {
        struct Answer: Decodable { let done: Bool }
        return (try? JSONDecoder().decode(Answer.self, from: Data(text.utf8)))?.done
    }
}

/// The bell's requests with the kinds this phone knows (0.31): a Core of
/// 0.31 tells a client that names none only the six kinds of before, and
/// counts only those; one before 0.31 refuses the longer words, and is
/// asked again without them.
public enum ListKinds {
    /// Every kind this phone shows, as the wire words them.
    public static let known = "done,asks,failed,checks,tasks,limit,renewed,resets"

    /// The list's words: `notifications [MOST] kinds …`, or without the
    /// kinds for a Core that does not know them.
    public static func notifications(most: Int? = nil, named: Bool = true) -> [String] {
        var words = ["notifications"]
        if let most { words.append(String(max(1, min(most, 500)))) }
        if named { words += ["kinds", known] }
        return words
    }

    /// Mark All Read, of every kind this phone shows.
    public static func readAll(named: Bool = true) -> [String] {
        ["read", "all"] + (named ? ["kinds", known] : [])
    }

    /// The refusal of a Core before 0.31 of words it does not know: its
    /// usage line, "moonship list rows | …".
    public static func refusesKinds(_ words: String) -> Bool {
        words.trimmingCharacters(in: .whitespacesAndNewlines).hasPrefix("moonship list rows")
    }
}
