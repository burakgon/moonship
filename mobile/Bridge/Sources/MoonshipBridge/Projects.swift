import Foundation

/// A workspace or bot ID is meaningful only on the connection that
/// supplied it. Discard selections after a handoff, even to the same host.
public struct ProjectID: Hashable, Sendable, Decodable {
    fileprivate static let key = CodingUserInfoKey(rawValue: "projectConnection")!
    let connection: UUID
    let value: String
    /// The same on every connection, so a row keeps its place in a list.
    /// It never reaches a computer.
    public var key: Data { Data(value.utf8) }

    public init(from decoder: any Decoder) throws {
        guard let origin = decoder.userInfo[Self.key] as? UUID else { throw BridgeFailure.malformed }
        connection = origin
        value = try decoder.singleValueContainer().decode(String.self)
        guard !value.isEmpty, value.utf8.count <= 4096, !value.utf8.contains(0) else { throw BridgeFailure.malformed }
    }
}

/// The computer owns project membership. A shell's current directory
/// can change independently of the workspace where it was opened.
public struct ProjectWorkspace: Identifiable, Decodable, Sendable, Equatable {
    public let id: ProjectID
    public let root, project, name, folder, branch, issue: String
    public let stage: ProjectStage
    public let terminals: [TerminalID]
    private let git, shared: Bool?
    public var isGit: Bool { git ?? (!branch.isEmpty || !folder.utf8.elementsEqual(root.utf8)) }
    /// Other workspaces use the same folder, and so the same files.
    public var sharesFolder: Bool { shared == true }
}

public enum ProjectStage: String, CaseIterable, Decodable, Sendable {
    case todo, doing, review, done
}

public struct ProjectBot: Identifiable, Decodable, Sendable, Equatable {
    public enum Interval: Int, Decodable, Sendable, CaseIterable {
        case manual = 0
        case hourly = 60
        case daily = 1440
        case weekly = 10080
    }

    public enum Status: String, Decodable, Sendable {
        case idle = ""
        case running, answered
        case needsInput = "needs_input"
        case failed, cancelled, stopping

        public var active: Bool { self == .running || self == .needsInput || self == .stopping }
    }

    public let id, workspace: ProjectID
    public let name, agent, instructions: String
    public let terminal: TerminalID
    public let status: Status
    public let next: UInt64
    public let revision: String?
    private let minutes: Interval
    fileprivate let turn: String?
    fileprivate var revisionArgument: [String] { revision.map { [$0] } ?? [] }
    public var interval: Interval { minutes }
    public var canStop: Bool {
        (status == .running || status == .needsInput) && turn?.isEmpty == false
    }
}

public struct BotMessage: Decodable, Sendable, Equatable {
    public enum Role: String, Decodable, Sendable { case user, assistant }
    public let role: Role
    public let text: String
}

private protocol ProjectResponse: Decodable, Sendable {
    var version: Int { get }
    func validate() throws
}

public struct ProjectCatalog: ProjectResponse {
    let version: Int
    public let workspaces: [ProjectWorkspace]
    public let bots: [ProjectBot]
    public let agents: [String]
    /// The computer keeps the names of workspaces and lets several use one
    /// folder. Earlier ones have a workspace for each folder.
    public let named: Bool

    private enum Key: String, CodingKey {
        case version, workspaces, bots, agents
        case named = "sharedWorkspaces"
        case whole = "workspaceCatalog"
    }

    public init(from decoder: any Decoder) throws {
        var list = try decoder.container(keyedBy: Key.self)
        // Where workspaces share a folder, the outer list has each folder
        // once for the apps of before. The whole one is inside.
        if list.contains(.whole) {
            list = try list.nestedContainer(keyedBy: Key.self, forKey: .whole)
            guard !list.contains(.whole) else { throw BridgeFailure.malformed }
        }
        version = try list.decode(Int.self, forKey: .version)
        workspaces = try list.decode([ProjectWorkspace].self, forKey: .workspaces)
        bots = try list.decode([ProjectBot].self, forKey: .bots)
        agents = try list.decode([String].self, forKey: .agents)
        named = try list.decodeIfPresent(Bool.self, forKey: .named) ?? false
    }

    fileprivate func validate() throws {
        guard workspaces.count <= 1024, bots.count <= 64 else { throw BridgeFailure.overflow }
        var ids = Set<ProjectID>()
        var folders = [Data: Bool]()
        var terminals = Set<TerminalID>()
        for item in workspaces {
            try Task.checkCancellation()
            // A folder stands twice only where both say that they share it.
            let shared = folders.updateValue(item.sharesFolder, forKey: Data(item.folder.utf8))
            guard ids.insert(item.id).inserted, shared == nil || shared == true && item.sharesFolder,
                [item.folder, item.root].allSatisfy({
                    $0.hasPrefix("/") && $0.utf8.count <= 4096 && !$0.utf8.contains(0)
                }),
                item.terminals.allSatisfy({ $0 != 0 && terminals.insert($0).inserted })
            else { throw BridgeFailure.malformed }
        }
        var botIDs = Set<ProjectID>()
        for bot in bots {
            if let revision = bot.revision {
                guard (1...128).contains(revision.utf8.count), revision.utf8.allSatisfy({ (32...126).contains($0) })
                else { throw BridgeFailure.malformed }
            }
            guard botIDs.insert(bot.id).inserted, ids.contains(bot.workspace),
                !bot.name.isEmpty, bot.name.utf8.count <= 128, bot.instructions.utf8.count <= 4096,
                (bot.interval == .manual) == (bot.next == 0)
            else { throw BridgeFailure.malformed }
        }
    }
}

private struct BotHistory: ProjectResponse {
    let version: Int
    let messages: [BotMessage]

    func validate() throws {
        guard messages.count <= 128 else { throw BridgeFailure.overflow }
    }
}

private struct ProjectLaunch: ProjectResponse {
    let version: Int
    let terminal: TerminalID

    func validate() throws {
        guard terminal != 0 else { throw BridgeFailure.malformed }
    }
}

public struct GitHubTask: Identifiable, Decodable, Sendable, Equatable {
    public enum Kind: String, Decodable, Sendable { case issue, pr }
    public enum State: String, Decodable, Sendable { case open, closed, draft, merged }

    public let kind: Kind
    public let state: State
    public let number: Int
    public let title, author: String
    public let url: URL

    public var id: Int { number }
}

/// Preserve the exact workspace and repository shown to the user. Keep
/// navigation, local links and confirmed issue changes on this same result.
public struct ProjectTasks: Sendable {
    public let workspace: ProjectID
    public let repo: String
    public let items: [GitHubTask]

    public func reference(_ task: GitHubTask) -> String { repo + "#" + String(task.number) }
}

private struct GitHubResponse: ProjectResponse {
    let version: Int
    let repo: String
    let items: [GitHubTask]

    func validate() throws {
        let parts = repo.split(separator: "/", omittingEmptySubsequences: false)
        guard parts.count == 2, let owner = parts.first, let name = parts.last,
            (1...39).contains(owner.utf8.count), owner.first != "-", owner.last != "-",
            owner.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") }),
            (1...100).contains(name.utf8.count), name != ".", name != "..",
            name.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || "-._".contains($0)) }),
            items.count <= 200
        else { throw BridgeFailure.malformed }
        var seen = Set<Int>()
        for item in items {
            let kind = item.kind == .issue ? "issues" : "pull"
            guard (1...Int(Int32.max)).contains(item.number), seen.insert(item.number).inserted,
                item.kind == .pr || item.state == .open || item.state == .closed,
                item.url.absoluteString == "https://github.com/\(repo)/\(kind)/\(item.number)",
                item.title.utf8.count <= 4096, item.author.utf8.count <= 256
            else { throw BridgeFailure.malformed }
        }
    }
}

private struct ProjectConfirmation: ProjectResponse {
    let version: Int
    func validate() throws {}
}

public struct ProjectRequest: Sendable {
    let args: [String]
    fileprivate let connection: UUID

    var readOnly: Bool {
        switch args.first {
        case "list", "github", "bot-history": true
        default: false
        }
    }

    // Decode only this request's response, off the terminal transport.
    @concurrent fileprivate func decode<Value: ProjectResponse>(_ data: Data) async throws -> Value {
        var r = Reader(data)
        let tag = try r.u8()
        if tag == 4 { throw BridgeFailure.remote(try r.string()) }
        guard tag == 18 else { throw BridgeFailure.malformed }
        let json = try r.blob()
        let decoder = JSONDecoder()
        decoder.userInfo[ProjectID.key] = connection
        guard r.available == 0, let value = try? decoder.decode(Value.self, from: json),
            value.version == 1
        else { throw BridgeFailure.malformed }
        try value.validate()
        return value
    }
}

extension Bridge {
    private func project<Value: ProjectResponse>(_ operation: String, _ id: ProjectID? = nil, args: [String] = [])
        async throws -> Value
    {
        var values = [operation]
        if let id {
            guard id.connection == projectConnection else { throw WorkspaceIssue.changed }
            values.append(id.value)
        }
        let call = ProjectRequest(args: values + args, connection: projectConnection)
        guard case .projects(let data) = try await request(.projects(call)) else { throw BridgeFailure.malformed }
        return try await call.decode(data)
    }

    public func projects() async throws -> ProjectCatalog {
        try await project("list")
    }

    public func addProject(_ folder: String) async throws -> ProjectCatalog {
        try await project("add", args: [folder])
    }

    public func moveProject(_ id: ProjectID, to stage: ProjectStage) async throws -> ProjectCatalog {
        try await project("move", id, args: [stage.rawValue])
    }

    public func forgetProject(_ id: ProjectID) async throws -> ProjectCatalog {
        try await project("forget", id)
    }

    public func github(_ id: ProjectID) async throws -> ProjectTasks {
        let result: GitHubResponse = try await project("github", id)
        return ProjectTasks(workspace: id, repo: result.repo, items: result.items)
    }

    public func linkProject(_ task: GitHubTask, in tasks: ProjectTasks) async throws -> ProjectCatalog {
        guard tasks.items.contains(task) else { throw WorkspaceIssue.changed }
        return try await project("link", tasks.workspace, args: [tasks.reference(task)])
    }

    public func unlinkProject(_ id: ProjectID) async throws -> ProjectCatalog {
        try await project("link", id, args: [""])
    }

    /// Call only from the confirmation for this exact issue. A lost
    /// receipt requires another read before any further change.
    public func confirmIssueChange(_ task: GitHubTask, in tasks: ProjectTasks) async throws {
        guard task.kind == .issue, tasks.items.contains(task) else { throw WorkspaceIssue.changed }
        let state = task.state == .open ? "closed" : "open"
        let _: ProjectConfirmation = try await project(
            "github-state", tasks.workspace, args: [tasks.repo, "issue", String(task.number), state, "confirm"])
    }

    public func addBot(in workspace: ProjectID, name: String, agent: String, instructions: String)
        async throws -> ProjectCatalog
    {
        try await project("bot-add", workspace, args: [name, agent, instructions])
    }

    public func editBot(_ bot: ProjectBot, name: String, agent: String, instructions: String)
        async throws -> ProjectCatalog
    {
        try await project("bot-edit", bot.id, args: [name, agent, instructions] + bot.revisionArgument)
    }

    public func scheduleBot(_ bot: ProjectBot, interval: ProjectBot.Interval) async throws -> ProjectCatalog {
        try await project("bot-schedule", bot.id, args: [String(interval.rawValue)] + bot.revisionArgument)
    }

    public func removeBot(_ bot: ProjectBot) async throws -> ProjectCatalog {
        try await project("bot-remove", bot.id, args: bot.revisionArgument)
    }

    public func runBot(_ bot: ProjectBot, message: String = "") async throws -> TerminalID {
        let result: ProjectLaunch = try await project("bot-run", bot.id, args: [message] + bot.revisionArgument)
        return result.terminal
    }

    public func stopBot(_ bot: ProjectBot) async throws -> ProjectCatalog {
        guard bot.canStop, let receipt = bot.turn else { throw WorkspaceIssue.changed }
        return try await project("bot-stop", bot.id, args: [receipt])
    }

    public func botHistory(_ bot: ProjectBot) async throws -> [BotMessage] {
        let result: BotHistory = try await project("bot-history", bot.id)
        return result.messages
    }

    public func openProject(_ id: ProjectID) async throws -> TerminalID {
        let result: ProjectLaunch = try await project("open", id)
        return result.terminal
    }

    /// Start another workspace with the files of this one. Only a computer
    /// that keeps names can. The reply may be lost after it was saved.
    public func shareProject(_ id: ProjectID, title: String, agent: AgentSetup.Program? = nil) async throws
        -> WorkspaceResult
    {
        guard let title = WorkspaceProject.title(title) else { throw WorkspaceIssue.invalid }
        let program = agent.map { ["--agent", $0.rawValue] } ?? []
        do {
            let result: ProjectLaunch = try await project("share", id, args: [title] + program)
            return .opened(result.terminal)
        } catch BridgeFailure.remote(let reason) {
            // The computer refused it in words. Say what is known here in
            // the language of this device, and anything else as it came.
            switch reason {
            case "Workspace saved. Open it from Projects to retry the terminal.": return .saved
            case "That name is already in use here. Choose another workspace name.": throw WorkspaceIssue.conflict
            case "That agent is no longer installed. Choose another.": throw WorkspaceIssue.unavailable
            case "Projects is full. Forget a closed workspace first.": throw WorkspaceIssue.full
            case "This workspace is no longer saved. Refresh Projects.": throw WorkspaceIssue.changed
            case "This workspace folder moved or is unavailable. Check the folder on this computer.":
                throw WorkspaceIssue.missing
            default: throw BridgeFailure.remote(reason)
            }
        } catch let problem as WorkspaceIssue {
            throw problem
        } catch {
            throw WorkspaceIssue.check
        }
    }
}
