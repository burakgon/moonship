import Foundation

/// A workspace ID is meaningful only on the connection that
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
    public let root, project, name, folder, branch: String
    private let deletable: Bool?
    public var canDelete: Bool { deletable == true }
    public let terminals: [TerminalID]
    private let git, shared, additional, session: Bool?
    public var isGit: Bool { git ?? (!branch.isEmpty || !folder.utf8.elementsEqual(root.utf8)) }
    /// Other workspaces use the same folder, and so the same files.
    public var sharesFolder: Bool { shared == true }
    /// Created as an extra shared row in an existing folder (not the folder's own base row).
    public var isAdditional: Bool { additional == true }
    /// A home-anchored Session row that is auto-removed when its last Terminal closes.
    public var isSession: Bool { session == true }
}

protocol ProjectResponse: Decodable, Sendable {
    var version: Int { get }
    func validate() throws
}

public struct ProjectCatalog: ProjectResponse {
    let version: Int
    public let workspaces: [ProjectWorkspace]
    public private(set) var workspaceTasks = false
    public private(set) var taskAgents: [String] = []
    /// The agents this computer can talk with in a chat, proven there by a
    /// real turn. A computer without the field has none.
    public private(set) var chatAgents: [String] = []
    public let agents: [String]
    /// The computer keeps the names of workspaces and lets several use one
    /// folder. Earlier ones have a workspace for each folder.
    public let named: Bool
    /// The computer supports `projects session`, optional `--cwd`, and row `session` flags (0.23 on).
    public let sessions: Bool

    private enum Key: String, CodingKey {
        case version, workspaces, agents, workspaceTasks, taskAgents, chatAgents, sessions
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
        workspaceTasks = try list.decodeIfPresent(Bool.self, forKey: .workspaceTasks) == true
        if workspaceTasks { taskAgents = try list.decodeIfPresent([String].self, forKey: .taskAgents) ?? [] }
        chatAgents = try list.decodeIfPresent([String].self, forKey: .chatAgents) ?? []
        agents = try list.decode([String].self, forKey: .agents)
        named = try list.decodeIfPresent(Bool.self, forKey: .named) ?? false
        sessions = try list.decodeIfPresent(Bool.self, forKey: .sessions) ?? false
    }

    func validate() throws {
        guard workspaces.count <= 1024 else { throw BridgeFailure.overflow }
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
    }
}

private struct ProjectLaunch: ProjectResponse {
    let version: Int
    let terminal: TerminalID

    func validate() throws {
        guard terminal != 0 else { throw BridgeFailure.malformed }
    }
}

public struct ProjectRequest: Sendable {
    let args: [String]
    fileprivate let connection: UUID

    var readOnly: Bool {
        switch args.first {
        case "list", "ship", "bases": true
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
    func project<Value: ProjectResponse>(_ operation: String, _ id: ProjectID? = nil, args: [String] = [])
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

    public func renameProject(_ id: ProjectID, name: String) async throws -> ProjectCatalog {
        try await project("rename", id, args: [name])
    }

    public func forgetProject(_ id: ProjectID) async throws -> ProjectCatalog {
        try await project("forget", id)
    }

    private static func cwdArgs(_ cwd: String?) -> [String] {
        guard let cwd, !cwd.isEmpty, cwd.utf8.count <= 4096,
            !cwd.unicodeScalars.contains(where: { $0.properties.generalCategory == .control }),
            cwd.hasPrefix("/") || cwd == "~" || cwd.hasPrefix("~/")
        else { return [] }
        return ["--cwd", cwd]
    }

    public func openProject(_ id: ProjectID, cwd: String? = nil) async throws -> TerminalID {
        let result: ProjectLaunch = try await project("open", id, args: Self.cwdArgs(cwd))
        return result.terminal
    }

    /// Atomically starts a new numbered Session anchored to the host's home folder.
    public func startSession(cwd: String? = nil) async throws -> TerminalID {
        let result: ProjectLaunch = try await project("session", args: Self.cwdArgs(cwd))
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

public struct DeletionPreview: ProjectResponse {
    let version: Int
    let key: String
    public let workspace: ProjectID
    public let name, folder, branch: String
    public let terminals: [TerminalID]
    public let uncommitted, commits, more: Int
    public let lost: [String]

    func validate() throws {
        guard key.utf8.count == 64, key.allSatisfy(\.isHexDigit), uncommitted >= 0, commits >= 0, more >= 0,
            ["deleted", "shared", "kept", "missing"].contains(folder)
        else { throw BridgeFailure.malformed }
    }
}

public struct DeletedWorkspace: ProjectResponse {
    let version: Int
    let deleted: Bool
    public let stash, branch: String
    func validate() throws {
        guard deleted else { throw BridgeFailure.malformed }
    }
}

extension Bridge {
    public func previewDeletion(_ id: ProjectID) async throws -> DeletionPreview {
        let preview: DeletionPreview = try await project("delete", id)
        guard preview.workspace == id else { throw BridgeFailure.malformed }
        return preview
    }

    public func delete(_ preview: DeletionPreview) async throws -> DeletedWorkspace {
        try await project("delete", preview.workspace, args: [preview.key])
    }
}

/// What the computer made: the new Terminal, the name it chose, and what to
/// check when copying ignored files had problems.
public struct StartedWorkspace: ProjectResponse, Equatable {
    let version: Int
    public let terminal: TerminalID
    public let name: String?
    public let warning: String?

    func validate() throws {
        guard terminal != 0 else { throw BridgeFailure.malformed }
    }
}

extension Bridge {
    /// Starts a workspace with `projects create` (a branch and folder of its
    /// own, from the base `key`) or `projects share` (the same folder, `key`
    /// nil). An empty `name` with a task lets the computer name it. Never
    /// sent again by itself: only a taken name is worth another try.
    public func start(
        from item: ProjectWorkspace, name: String, base key: Data?, latest: Bool, agent: String?, task: String?
    ) async throws -> StartedWorkspace {
        var args: [String]
        if let key {
            guard key.count == 32 else { throw BridgeFailure.malformed }
            args = [name, latest ? "--latest" : "--base", key.map { String(format: "%02x", $0) }.joined()]
        } else {
            args = [name]
        }
        if let agent, !agent.isEmpty { args += ["--agent", agent] }
        if let task, !task.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            guard task.utf8.count <= 16_384, !task.utf8.contains(0), agent?.isEmpty == false else {
                throw WorkspaceIssue.invalid
            }
            args += ["--task", task]
        }
        return try await project(key == nil ? "share" : "create", item.id, args: args)
    }
}
