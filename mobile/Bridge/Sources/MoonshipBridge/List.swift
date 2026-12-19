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
    /// The awake flag told again at its end; nil where it was not.
    public var awake: Bool?
    public init() {}
}

/// One entry of the bell's list, as the computer keeps it.
public struct ListNotice: Identifiable, Equatable, Sendable, Decodable {
    public enum Kind: String, Sendable { case done, asks, failed, checks, tasks }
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
