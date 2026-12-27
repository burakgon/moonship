import Foundation

/// A folder that an agent made while its conversation is in no project.
public struct MadeFolder: Decodable, Equatable, Sendable {
    public let terminal: TerminalID
    public let folder, name: String

    private enum Key: String, CodingKey { case terminal, folder, name }

    public init(from decoder: any Decoder) throws {
        let told = try decoder.container(keyedBy: Key.self)
        terminal = try told.decode(TerminalID.self, forKey: .terminal)
        folder = try told.decode(String.self, forKey: .folder)
        guard terminal != 0, folder.hasPrefix("/"), folder.utf8.count <= 4096, !folder.utf8.contains(0) else {
            throw BridgeFailure.malformed
        }
        name =
            (try? told.decodeIfPresent(String.self, forKey: .name)) ?? folder.split(separator: "/").last.map(
                String.init) ?? folder
    }

    /// As a finished turn of a chat names it.
    public init?(_ value: ChatValue?, terminal: TerminalID) {
        guard let folder = value?["folder"]?.string, folder.hasPrefix("/"), folder.utf8.count <= 4096 else {
            return nil
        }
        self.terminal = terminal
        self.folder = folder
        name = value?["name"]?.string ?? folder.split(separator: "/").last.map(String.init) ?? folder
    }
}

/// A conversation that went from no project to one, while that can be taken
/// back: `loose` are the files that stayed in the folder it was in, `left`
/// names them in the computer's words.
public struct MovedWork: Decodable, Equatable, Sendable {
    public let terminal: TerminalID
    public let folder, from, left: String
    public let loose: [String]

    private enum Key: String, CodingKey { case terminal, folder, from, left, loose }

    public init(from decoder: any Decoder) throws {
        let told = try decoder.container(keyedBy: Key.self)
        terminal = try told.decode(TerminalID.self, forKey: .terminal)
        folder = try told.decode(String.self, forKey: .folder)
        guard terminal != 0, folder.hasPrefix("/") else { throw BridgeFailure.malformed }
        func text(_ key: Key) -> String { ((try? told.decodeIfPresent(String.self, forKey: key)) ?? nil) ?? "" }
        (from, left) = (text(.from), text(.left))
        loose = Array((((try? told.decodeIfPresent([String].self, forKey: .loose)) ?? nil) ?? []).prefix(100))
    }
}

/// What turning a conversation without a project into one would mean, as its
/// computer looks at it (`projects turn-look`, 0.50).
public struct TurnLook: Equatable, Sendable {
    /// A folder of its own that the conversation has.
    public struct Own: Equatable, Hashable, Sendable, Identifiable {
        public let folder: String
        /// The agent works in it now; else it made it.
        public let works: Bool
        public let git: Bool
        /// What becomes of the conversation there. Where its computer does not
        /// say it: the agent is left alone where it works.
        public let goes: Goes
        public var id: String { folder }
        public var name: String { folder.split(separator: "/").last.map(String.init) ?? folder }
        public var parent: String {
            let parts = folder.split(separator: "/")
            return parts.count > 1 ? "/" + parts.dropLast().joined(separator: "/") : "/"
        }
    }

    public enum Goes: String, Sendable {
        /// The folder stays, and the agent is not touched.
        case stays
        /// The whole conversation goes along.
        case whole
        /// The agent goes on with a summary of it.
        case summary
    }

    public let can: Bool
    /// Why it cannot be done now, in the computer's words.
    public let waits: String
    /// A shell, and no agent's conversation.
    public let isShell: Bool
    public let agent: String
    /// Where it works; empty where that cannot be told.
    public let now: String
    /// The one to be chosen first stands first.
    public let own: [Own]
    /// The project that its folder is of already, and the work of it.
    public let project, projectName, work: String?
    /// Files it made in the folder for everything, which stay there.
    public let loose: [String]
    /// Commands that stop with the agent's program.
    public let ends: [String]
    /// What becomes of the conversation in a folder that is none of its own.
    public let goes: Goes
    /// Words that stand unsent in the program of a Terminal.
    public let prompt: String

    public init?(_ value: ChatValue) {
        guard let can = value["can"]?.bool else { return nil }
        func text(_ key: String) -> String { String((value[key]?.string ?? "").prefix(2000)) }
        self.can = can
        (waits, agent, now, prompt) = (text("waits"), text("agent"), text("now"), text("prompt"))
        isShell = value["kind"]?.string == "shell"
        let goes = value["goes"]?.string.flatMap(Goes.init) ?? .whole
        self.goes = goes
        own = Array(
            (value["own"]?.array ?? []).compactMap { one -> Own? in
                guard let folder = one["folder"]?.string, folder.hasPrefix("/"), folder.utf8.count <= 4096 else {
                    return nil
                }
                let works = one["how"]?.string == "works"
                return Own(
                    folder: folder, works: works, git: one["git"]?.bool ?? false,
                    goes: one["goes"]?.string.flatMap(Goes.init) ?? (works ? .stays : goes))
            }.prefix(64))
        let its = value["project"]
        project = its?["id"]?.string
        projectName = its?["name"]?.string
        work = its?["work"]?.string
        loose = Array((value["loose"]?.strings ?? []).prefix(100))
        ends = Array((value["ends"]?.strings ?? []).prefix(20))
    }
}

/// Where such a conversation goes on (`projects turn`).
public enum TurnTo: Equatable, Sendable {
    /// Its own folder becomes a project as it is.
    case own(String)
    /// A new folder.
    case new(folder: String, title: String)
    /// A project of its computer, or a piece of work in it, by their ids.
    case project(String, work: String? = nil)
    /// A new branch of one.
    case branch(String)

    /// The words it is asked with, under a key of its own.
    public func words(_ terminal: TerminalID, key: String) throws -> [String] {
        var order = [String: String]()
        switch self {
        case .own(let folder): order = ["to": "own", "folder": folder]
        case .new(let folder, let title): order = ["to": "new", "folder": folder, "title": title]
        case .project(let id, let work):
            order = ["to": "project", "id": id]
            order["work"] = work
        case .branch(let id): order = ["to": "branch", "id": id]
        }
        let json = try JSONSerialization.data(withJSONObject: order, options: [.sortedKeys, .withoutEscapingSlashes])
        return ["turn", String(terminal), key, String(decoding: json, as: UTF8.self)]
    }
}

/// What came of it.
public struct Turned: Equatable, Sendable {
    /// Its folder is asked about first, in the conversation: it goes on by
    /// itself after the yes.
    public let asks: Bool
    public let terminal: TerminalID
    /// The project it is in then.
    public let id: String
    /// Others without a project that work in the same folder and came along.
    public let with: [TerminalID]
    /// What is not as it was asked for, in the computer's words.
    public let warning: String

    public init?(_ value: ChatValue) {
        guard let state = value["state"]?.string, ["there", "trust"].contains(state),
            let terminal = value["terminal"]?.int.flatMap(TerminalID.init(exactly:)), terminal != 0
        else { return nil }
        asks = state == "trust"
        self.terminal = terminal
        id = value["id"]?.string ?? ""
        with = (value["with"]?.array ?? []).compactMap { $0.int.flatMap(TerminalID.init(exactly:)) }
        warning = value["warning"]?.string ?? ""
    }
}
