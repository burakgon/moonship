import Foundation

/// A workspace ID is meaningful only on the connection that
/// supplied it. Discard selections after a handoff, even to the same host.
public struct ProjectID: Hashable, Sendable, Decodable {
    fileprivate static let key = CodingUserInfoKey(rawValue: "projectConnection")!
    let connection: UUID
    let value: String
    /// The workspace's id as the computer's list names it (0.29: the rows'
    /// marks and the bell).
    public var word: String { value }
    /// The same on every connection, so a row keeps its place in a list.
    /// It never reaches a computer.
    public var key: Data { Data(value.utf8) }
    /// The bytes its 32 digits stand for, as the review of changes and the
    /// files of a folder are asked for by it.
    var bytes: Data {
        get throws {
            guard let bytes = Data(digits: value), bytes.count == 16 else { throw BridgeFailure.malformed }
            return bytes
        }
    }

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
    private let git, shared: Bool?
    public var isGit: Bool { git ?? (!branch.isEmpty || !folder.utf8.elementsEqual(root.utf8)) }
    /// It is in Git, or is a folder without it that holds repositories: there
    /// is something to commit, and branches to start.
    public var holdsGit: Bool { isGit || !repos.isEmpty }
    /// The branch it is on: its own, and in a folder without Git the one that
    /// all of its repositories are on, but for those whose folder is gone.
    /// Empty once they are on others.
    public var on: String {
        let there = repos.filter { !$0.isMissing }
        guard !isGit, let first = there.first, there.allSatisfy({ $0.branch == first.branch }) else { return branch }
        return first.branch
    }
    /// Every branch that something of it is on, to find it by.
    public var branches: [String] { repos.isEmpty ? [branch] : repos.map(\.branch) }
    /// Other workspaces use the same folder, and so the same files.
    public var sharesFolder: Bool { shared == true }
    /// Outside the list it goes by its project's name: the project's own
    /// folder, which the computer calls by its branch, unless it was given a
    /// name. As Android's `displayName`.
    public var goesByProject: Bool {
        folder.utf8.elementsEqual(root.utf8) && !sharesFolder && (name == branch || name == project || branch.isEmpty)
    }
    /// On the row of a project's own folder (0.27): what the project was
    /// last started with.
    public let lastStart: LastStart?
    /// On every row of a project that chose them in its settings (0.29).
    private let color, mark: Loose<String>?
    private let pinned, archived: Loose<Bool>?
    private let added: Loose<Int>?
    private let repositories: Loose<ProjectRepository.Row>?
    /// Since 0.50: on the row of a project's own folder its repository and the
    /// others it knows of; on that of a folder in no project what it is, and
    /// what was made in it; on any what came here out of no project.
    private let origin: Loose<String>?
    private let remotes: Loose<[String]>?
    private let gone, missing, temp, general, saved, named: Loose<Bool>?
    private let madeFolders: Loose<Lossy<MadeFolder>>?
    private let movedHere: Loose<Lossy<MovedWork>>?

    private enum CodingKeys: String, CodingKey {
        case id, root, project, name, folder, branch, deletable, terminals, git, shared, lastStart, color, mark, pinned
        case archived, added, repositories, origin, remotes, gone, missing, temp, general, saved, named
        case madeFolders = "made"
        case movedHere = "moved"
    }

    /// Its Git repositories, where the computer tells them: there are more
    /// than one, or its folder has no Git of its own and holds some. The one
    /// that agents start in comes first. A project of one repository has
    /// none here: the row alone stands for it.
    public var repos: [ProjectRepository] { repositories?.value?.all ?? [] }

    /// The repository of its project's folder, on the server that has it.
    public var repository: RepositoryPlace? { origin?.value.flatMap(RepositoryPlace.init(origin:)) }
    /// The others that folder has as remotes: where it is a fork, what it is
    /// one of.
    public var upstreams: [String] { Array((remotes?.value ?? []).prefix(64)) }
    /// Its folder is not there any more.
    public var isGone: Bool { gone?.value == true || missing?.value == true }
    /// It is in no project: something runs in this folder, or did.
    public var isLoose: Bool { temp?.value == true }
    /// Its folder is one for files of all kinds, as the home folder: it never
    /// becomes a project.
    public var isGeneral: Bool { general?.value == true }
    /// A person gave it its name; else that was made of the first words
    /// written for it, or its computer does not tell (before 0.50).
    public var isNamed: Bool { named?.value == true }
    /// A conversation in it comes back after a restart.
    public var isSaved: Bool { saved?.value == true }
    /// The folders that agents made in it, each by its Terminal.
    public var made: [MadeFolder] { madeFolders?.value?.items ?? [] }
    /// The conversations that came here out of no project, while that can be
    /// taken back.
    public var moved: [MovedWork] { movedHere?.value?.items ?? [] }

    /// Its project stands before the others in every list.
    public var isPinned: Bool { pinned?.value == true }
    /// Its project was taken out of the lists, with all that is in it.
    public var isArchived: Bool { archived?.value == true }
    /// Its place in the order in which the computer's workspaces were added,
    /// which it keeps wherever the list has it; nil until something in the
    /// list was moved: they are listed in that order then.
    public var place: Int? { added?.value }

    /// The colour its project chose, one of `AgentProfile.colours`; nil
    /// where it chose none, or a word this app does not know.
    public var colour: String? {
        color?.value.flatMap { AgentProfile.colours.contains($0) ? $0 : nil }
    }

    /// The letters or the emoji its project chose for its tile: up to two
    /// characters, as the computer keeps them; nil for none.
    public var letters: String? {
        guard let mark = mark?.value?.trimmingCharacters(in: .whitespacesAndNewlines), !mark.isEmpty,
            mark.count <= 2, mark.utf8.count <= 64,
            !mark.unicodeScalars.contains(where: { $0.properties.generalCategory == .control || $0.properties.generalCategory == .format && $0.value != 0x200D && !(0xFE00...0xFE0F).contains($0.value) })
        else { return nil }
        return mark
    }
}

/// What a computer may also have written as something else: read where it is
/// what is meant, else left unread, never the whole answer.
struct Loose<Value: Decodable & Sendable & Equatable>: Decodable, Sendable, Equatable {
    let value: Value?

    init(from decoder: any Decoder) throws {
        value = try? decoder.singleValueContainer().decode(Value.self)
    }
}

/// What a project, or the whole computer, was last started with (0.27):
/// the profile, "" for a Terminal only, and for a new workspace the place.
/// Each is nil where the computer does not say it. The computer's own place
/// is the one for every project that has none set.
public struct LastStart: Sendable, Equatable, Decodable {
    public enum Place: String, Sendable {
        /// A workspace on a branch of its own.
        case branch
        /// In the project's folder.
        case folder
    }

    public let profile: String?
    public let place: Place?
    /// The profile a start opens on, whatever was used last: of a project,
    /// the one a person set for it; of the computer, the one for every
    /// project that has none, which a computer of before does not tell.
    public let always: String?
    /// The place a person set for a project, wherever the last one went.
    public let alwaysPlace: Place?

    public init(profile: String? = nil, place: Place? = nil, always: String? = nil, alwaysPlace: Place? = nil) {
        self.profile = profile
        self.place = place
        self.always = always
        self.alwaysPlace = alwaysPlace
    }

    private enum Key: String, CodingKey { case profile, place, always, alwaysPlace }

    /// A word it does not know is left unread, not the list.
    public init(from decoder: any Decoder) throws {
        let keys = try decoder.container(keyedBy: Key.self)
        profile = (try? keys.decodeIfPresent(String.self, forKey: .profile)) ?? nil
        always = (try? keys.decodeIfPresent(String.self, forKey: .always)) ?? nil
        let place = { (key: Key) in ((try? keys.decodeIfPresent(String.self, forKey: key)) ?? nil).flatMap(Place.init) }
        self.place = place(.place)
        alwaysPlace = place(.alwaysPlace)
    }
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
    /// The computer lists its agents' conversations and resumes one
    /// (`projects conversations`, `projects resume`).
    public private(set) var conversations = false
    /// The agents as they are set up there (0.25), in its order; nil from a
    /// computer of before profiles, where agents start as they always did.
    public private(set) var profiles: [AgentProfile]?
    /// The profile last started on the computer at all (0.27); nil from a
    /// computer that does not note starts.
    public private(set) var lastStart: LastStart?
    /// The computer lists and runs a project's actions (0.29).
    public private(set) var actions = false
    /// The computer reads its workspaces' pull requests (0.29).
    public private(set) var pullRequests = false
    /// The computer gives each workspace with a folder of its own ports of
    /// its own, and tells what has them.
    public private(set) var ports = false
    /// The computer keeps the order a person gives its list, and tells every
    /// device of it at once, as of a project that is pinned or archived.
    public private(set) var arranges = false
    /// The groups a person put its projects in, in the order of the list.
    public private(set) var groups = [ProjectGroup]()
    /// A project can have several Git repositories there, and new work a
    /// branch in each.
    public private(set) var holdsRepositories = false
    /// Counts what changes on the computer about its phones and what they
    /// reach through it. Another number than in its last answer means that
    /// it is asked again; nil from a Moonship that does not know the question.
    public private(set) var network: UInt64?
    /// What the computer does of itself about new versions (0.47); nil from
    /// one that does nothing of itself.
    public private(set) var byItself: ByItself?
    /// How Moonship is set up in its agents (0.43).
    public private(set) var agentSetup: MoonshipSetup?
    /// It makes, clones and adds the folder of a start (0.50): ``BeginOrder``.
    public private(set) var begins = false
    /// It turns a conversation without a project into one (0.50): ``TurnLook``.
    public private(set) var turns = false
    /// The folders that something runs in there, or did, and that are in no
    /// project (0.50), each as a row of its own.
    public private(set) var temps = [ProjectWorkspace]()
    /// The repositories that it is cloning as projects (0.50).
    public private(set) var coming = [ComingProject]()

    private enum Key: String, CodingKey {
        case version, workspaces, agents, workspaceTasks, taskAgents, chatAgents, conversations, profiles, lastStart
        case actions, pullRequests, ports, groups, network, byItself, agentSetup, temps, coming, turns
        case begins = "begin"
        case arranges = "projectOrder"
        case holdsRepositories = "projectRepositories"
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
        conversations = try list.decodeIfPresent(Bool.self, forKey: .conversations) == true
        if list.contains(.profiles) {
            profiles = (try? list.decode(Lossy<AgentProfile>.self, forKey: .profiles))?.items ?? []
        }
        lastStart = (try? list.decodeIfPresent(LastStart.self, forKey: .lastStart)) ?? nil
        actions = (try? list.decodeIfPresent(Bool.self, forKey: .actions)) == true
        pullRequests = (try? list.decodeIfPresent(Bool.self, forKey: .pullRequests)) == true
        ports = (try? list.decodeIfPresent(Bool.self, forKey: .ports)) == true
        arranges = (try? list.decodeIfPresent(Bool.self, forKey: .arranges)) == true
        holdsRepositories = (try? list.decodeIfPresent(Bool.self, forKey: .holdsRepositories)) == true
        network = (try? list.decodeIfPresent(UInt64.self, forKey: .network)) ?? nil
        byItself = (try? list.decodeIfPresent(ByItself.self, forKey: .byItself)) ?? nil
        agentSetup = (try? list.decodeIfPresent(MoonshipSetup.self, forKey: .agentSetup)) ?? nil
        begins = ((try? list.decodeIfPresent(Int.self, forKey: .begins)) ?? nil) ?? 0 > 0
        turns = ((try? list.decodeIfPresent(Int.self, forKey: .turns)) ?? nil) ?? 0 > 0
        let ids = Set(workspaces.map(\.id))
        temps = ((try? list.decode(Lossy<ProjectWorkspace>.self, forKey: .temps))?.items ?? []).filter {
            $0.folder.hasPrefix("/") && !ids.contains($0.id)
        }
        coming = ((try? list.decode(Lossy<ComingProject>.self, forKey: .coming))?.items ?? []).filter {
            !ids.contains($0.id)
        }
        if arranges {
            let told = (try? list.decode(Lossy<ProjectGroup>.self, forKey: .groups))?.items ?? []
            groups = ProjectGroup.holding(told, of: workspaces)
        }
    }

    /// A catalog as a computer writes it, read for a connection of its own:
    /// its workspaces can't be asked for on any other.
    public init(reading json: Data) throws {
        let decoder = JSONDecoder()
        decoder.userInfo[ProjectID.key] = UUID()
        self = try decoder.decode(Self.self, from: json)
        try validate()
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

/// Some projects of one computer under a name of their own, as a person put
/// them together in its list.
public struct ProjectGroup: Identifiable, Sendable, Equatable, Decodable {
    public let id, name: String
    /// One of `AgentProfile.colours`; nil for none, or a word this app does
    /// not know.
    public let colour: String?
    /// Its projects by their folders, in the order of the list.
    public private(set) var projects: [String]

    private enum Key: String, CodingKey {
        case id, name, projects
        case colour = "color"
    }

    public init(from decoder: any Decoder) throws {
        let list = try decoder.container(keyedBy: Key.self)
        id = try list.decode(String.self, forKey: .id)
        name = try list.decode(String.self, forKey: .name)
        colour = (try? list.decodeIfPresent(String.self, forKey: .colour)).flatMap {
            AgentProfile.colours.contains($0) ? $0 : nil
        }
        projects = try list.decode(Lossy<String>.self, forKey: .projects).items
        guard !id.isEmpty, id.utf8.count <= 256, !id.contains(where: \.isWhitespace), !name.isEmpty else {
            throw BridgeFailure.malformed
        }
    }

    /// Those that hold projects of the list, each project in one at most.
    fileprivate static func holding(_ told: [ProjectGroup], of workspaces: [ProjectWorkspace]) -> [ProjectGroup] {
        var free = Set(workspaces.map(\.root))
        var ids = Set<String>()
        return told.compactMap { group in
            var group = group
            group.projects.removeAll { free.remove($0) == nil }
            return !group.projects.isEmpty && ids.insert(group.id).inserted ? group : nil
        }
    }
}

/// An agent as it is set up on a computer (0.25): `claude`, Claude Code as
/// it is installed, or `claude@work`, with a home, arguments, a model and
/// an effort of its own. Where its program and home are is the computer's
/// alone: they are not kept here.
public struct AgentProfile: Sendable, Equatable, Identifiable, Decodable {
    public let id: String
    /// The agent's program as the app knows it: claude, codex, agy, pi, opencode.
    public let agent: String
    /// What people read: "Claude Code", "Claude Code · Work".
    public let title: String
    public let name, arguments, model, effort: String
    /// The profile whose plan reading this one's is (0.27): the first of
    /// those that sign in with one folder and the same variables. Its own
    /// id where it is alone, or where the computer does not say.
    public let usageOf: String
    /// What starts in its place while its plan is used up (0.29): another
    /// profile's id, or none.
    public let fallback: String
    /// No picker offers it (0.29); it stays set up, and its conversations
    /// still resume.
    public let hidden: Bool
    /// The colour that marks it wherever it is named (0.29): blue, orange,
    /// purple, teal, red, green, pink or yellow; "" for none.
    public let colour: String

    public static let colours = ["blue", "orange", "purple", "teal", "red", "green", "pink", "yellow"]

    public init(
        id: String, agent: String, title: String = "", name: String = "", arguments: String = "", model: String = "",
        effort: String = "", usageOf: String = "", fallback: String = "", hidden: Bool = false, colour: String = ""
    ) {
        self.id = id
        self.agent = agent
        self.title = title.isEmpty ? AgentName.title(agent) : title
        self.name = name
        self.arguments = arguments
        self.model = model
        self.effort = effort
        self.usageOf = usageOf.isEmpty ? id : usageOf
        self.fallback = fallback == id ? "" : fallback
        self.hidden = hidden
        self.colour = Self.colours.contains(colour) ? colour : ""
    }

    /// What follows the `@` of its id: none for the agent as it is.
    public var slug: String { id.firstIndex(of: "@").map { String(id[id.index(after: $0)...]) } ?? "" }

    private enum Key: String, CodingKey {
        case id, agent, title, name, arguments, model, effort, usageOf, fallback, hidden, colour
    }

    /// An agent's name as a computer gives it: a word of small letters,
    /// digits and dashes. Agents the app has no mark of (Gemini CLI, Qwen
    /// Code and others of 0.29) are read by the computer's own title.
    public static func plainName(_ agent: String) -> Bool {
        !agent.isEmpty && agent.utf8.count <= 32
            && agent.unicodeScalars.allSatisfy { ("a"..."z").contains($0) || ("0"..."9").contains($0) || $0 == "-" }
    }

    /// One without an id of its agent's is not read; members it does not
    /// know are left unread.
    public init(from decoder: any Decoder) throws {
        let list = try decoder.container(keyedBy: Key.self)
        func text(_ key: Key) -> String { (try? list.decodeIfPresent(String.self, forKey: key)) ?? "" }
        let agent = text(.agent)
        let id = text(.id)
        guard Self.plainName(agent), id == agent || id.hasPrefix(agent + "@") && id.count > agent.count + 1,
            id.utf8.count <= 256, !id.contains(where: { $0.isWhitespace || $0.isNewline })
        else { throw BridgeFailure.malformed }
        // Another of the same agent, or none.
        let usageOf = text(.usageOf)
        let fallback = text(.fallback)
        let named = fallback.utf8.count <= 256 && !fallback.contains(where: { $0.isWhitespace || $0.isNewline })
        self.init(
            id: id, agent: agent, title: String(text(.title).prefix(200)), name: text(.name),
            arguments: text(.arguments), model: text(.model), effort: text(.effort),
            usageOf: usageOf == agent || usageOf.hasPrefix(agent + "@") && usageOf.utf8.count <= 256 ? usageOf : "",
            fallback: named ? fallback : "", hidden: (try? list.decodeIfPresent(Bool.self, forKey: .hidden)) == true,
            colour: text(.colour))
    }

    /// The profiles of an answer to `profiles` (tag 62); nil where it has none.
    public static func list(reading text: String) -> [AgentProfile]? {
        struct Answer: Decodable { let profiles: Lossy<AgentProfile> }
        return (try? JSONDecoder().decode(Answer.self, from: Data(text.utf8)))?.profiles.items
    }
}

/// A list read member by member: one that cannot be read is left out.
struct Lossy<Element: Decodable & Sendable>: Decodable, Sendable {
    let items: [Element]
    /// Whatever stands there, read past.
    private struct Skip: Decodable {
        init(from decoder: any Decoder) throws {}
    }

    init(from decoder: any Decoder) throws {
        var list = try decoder.unkeyedContainer()
        var items = [Element]()
        while !list.isAtEnd {
            if let item = try? list.decode(Element.self) {
                items.append(item)
            } else if (try? list.decode(Skip.self)) == nil {
                break
            }
        }
        self.items = items
    }
}

extension Lossy: Equatable where Element: Equatable {}

struct ProjectLaunch: ProjectResponse {
    let version: Int
    let terminal: TerminalID

    func validate() throws {
        guard terminal != 0 else { throw BridgeFailure.malformed }
    }
}

public struct ProjectRequest: Sendable {
    let args: [String]
    let connection: UUID

    var readOnly: Bool {
        switch args.first {
        case "list", "ship", "bases", "files", "conversations", "pulls", "pull-page", "pull-log": true
        case "places", "look", "check", "left", "left-file", "coming", "turn-look": true
        case "actions", "ports": args.count == 2
        // Of a person's own on GitHub; those of a project by its folder.
        case "repositories": args.dropFirst().first?.hasPrefix("--") == true
        default: false
        }
    }

    // Decode only this request's response, off the terminal transport.
    @concurrent fileprivate func decode<Value: ProjectResponse>(_ data: Data) async throws -> Value {
        let json = try Self.told(data)
        let decoder = JSONDecoder()
        decoder.userInfo[ProjectID.key] = connection
        guard let value = try? decoder.decode(Value.self, from: json), value.version == 1 else {
            throw BridgeFailure.malformed
        }
        try value.validate()
        return value
    }

    /// An answer that is a list, one to a line.
    @concurrent fileprivate func lines(_ data: Data) async throws -> [String] {
        try Self.told(data).split(separator: UInt8(ascii: "\n")).map { String(decoding: $0, as: UTF8.self) }
    }

    /// What the computer said, or its words where it refused.
    private static func told(_ data: Data) throws -> Data {
        var r = Reader(data)
        let tag = try r.u8()
        if tag == 4 { throw BridgeFailure.remote(try r.string()) }
        guard tag == 18 else { throw BridgeFailure.malformed }
        let answer = try r.blob()
        guard r.available == 0 else { throw BridgeFailure.malformed }
        return answer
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

    /// Moves something in the list, or changes its groups, in the words of
    /// the computer's own command, `order …` or `groups …`: the list as it is
    /// then. Without an answer it may have been done: it is not asked again,
    /// the list is read.
    public func arrangeProjects(_ words: [String]) async throws -> ProjectCatalog {
        guard let operation = words.first else { throw WorkspaceIssue.invalid }
        return try await project(operation, args: Array(words.dropFirst()))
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

public struct DeletionPreview: ProjectResponse {
    let version: Int
    let key: String
    public let workspace: ProjectID
    public let name, folder, branch: String
    public let terminals: [TerminalID]
    public let uncommitted, commits, more: Int
    public let lost: [String]
    private let repositories: [RepositoryLoss]?
    private let loose: [String]?

    /// What each of several repositories loses: the numbers above are those
    /// of all of them together.
    public var repos: [RepositoryLoss] { repositories ?? [] }
    /// What was made or changed beside them, which Git knows nothing of.
    public var beside: [String] { loose ?? [] }

    func validate() throws {
        guard key.utf8.count == 64, key.allSatisfy(\.isHexDigit), uncommitted >= 0, commits >= 0, more >= 0,
            ["deleted", "shared", "kept", "missing"].contains(folder), repos.count <= 64, repos.allSatisfy(\.whole)
        else { throw BridgeFailure.malformed }
    }
}

public struct DeletedWorkspace: ProjectResponse {
    let version: Int
    let deleted: Bool
    public let stash, branch: String
    private let repositories: [RepositoryKept]?
    /// Of each of several repositories.
    public var repos: [RepositoryKept] { repositories ?? [] }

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

    /// Where new branches can start: in the project of a workspace, or in one
    /// of its repositories by that one's id.
    public func bases(of id: ProjectID) async throws -> ProjectBases {
        do { return try await project("bases", id) } catch BridgeFailure.remote(Self.unborn) {
            throw WorkspaceIssue.noHistory
        }
    }

    /// The files of a workspace's folder, or of one repository of its project
    /// by that one's id, for a name after "@": as they are there now, or as
    /// they are on the branch whose `key` `bases` told. A computer of before
    /// does not know the question.
    public func files(of id: ProjectID, on key: Data? = nil) async throws -> [String] {
        guard id.connection == projectConnection else { throw WorkspaceIssue.changed }
        let call = ProjectRequest(
            args: ["files", id.value] + (key.map { [$0.digits] } ?? []), connection: projectConnection)
        guard case .projects(let data) = try await request(.projects(call)) else { throw BridgeFailure.malformed }
        return try await call.lines(data)
    }

    /// One more repository of its project for a piece of work: a branch of
    /// the same name, in a folder beside its others. Never asked again by
    /// itself.
    public func join(_ repository: ProjectID, to workspace: ProjectID) async throws -> JoinedRepository {
        guard repository.connection == projectConnection else { throw WorkspaceIssue.changed }
        return try await project("join", workspace, args: [repository.value])
    }

    /// As the computer says that nothing was committed yet where a branch
    /// has to start.
    private static let unborn = "Make the first commit before creating a workspace."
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
    /// nil). An empty `name` with a task lets the computer name it; `choice`
    /// is what is said with the agent: `--model M --effort E`. Never sent
    /// again by itself: only a taken name is worth another try. With a branch
    /// in each of `several` repositories each says for itself where that
    /// starts, and `key` nothing.
    public func start(
        from item: ProjectWorkspace, name: String, base key: Data?, latest: Bool, agent: String?, task: String?,
        choice: [String] = [], several: BranchInEach? = nil
    ) async throws -> StartedWorkspace {
        var args: [String]
        if let several {
            args = [name] + (try several.words(on: projectConnection))
        } else if let key {
            guard key.count == 32 else { throw BridgeFailure.malformed }
            args = [name, latest ? "--latest" : "--base", key.digits]
        } else {
            args = [name]
        }
        if let agent, !agent.isEmpty { args += ["--agent", agent] + choice }
        if let task, !task.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            guard task.utf8.count <= 16_384, !task.utf8.contains(0), agent?.isEmpty == false else {
                throw WorkspaceIssue.invalid
            }
            args += ["--task", task]
        }
        do {
            return try await project(key == nil && several == nil ? "share" : "create", item.id, args: args)
        } catch BridgeFailure.remote(let words) where Self.isTaken(words) {
            throw WorkspaceIssue.conflict
        } catch BridgeFailure.remote(let words) where Self.unsure.contains(words) {
            throw WorkspaceIssue.check
        }
    }

    /// As the computer says that a name is taken: nothing was made then.
    private static let taken = [
        "That name is already in use here. Choose another workspace name.",
        "This branch or folder already exists. Choose another name.",
    ]
    /// Also in one of several repositories, which it names then. What it says
    /// behind that, where something of the try could not be taken back, has
    /// to be read by the person.
    private static func isTaken(_ words: String) -> Bool {
        taken.contains(words) || words.contains(" already. Write another name") && !words.contains(" is still in ")
    }
    /// As it says that it does not know whether something was made.
    private static let unsure = [
        "Could not confirm the change. Refresh and check this computer before trying again.",
        "The result is uncertain. Refresh before trying again.",
    ]
}

extension ProjectWorkspace {
    /// One of its repositories as a workspace of its own, for what is done
    /// in that one alone: with its id, its folder and its branch, and with
    /// the Terminals of the row, whose agents work in all of them. That of
    /// the row's own folder is the row itself.
    public func alone(_ repo: ProjectRepository) -> ProjectWorkspace {
        guard repo.id != id else { return self }
        return ProjectWorkspace(
            id: repo.id, root: repo.source, project: project, name: name, folder: repo.folder, branch: repo.branch,
            deletable: deletable, terminals: terminals, git: true, shared: shared, lastStart: nil, color: color, mark: mark,
            pinned: pinned, archived: archived, added: added, repositories: nil, origin: nil, remotes: nil, gone: nil,
            missing: nil, temp: nil, general: nil, saved: nil, named: named, madeFolders: nil, movedHere: nil)
    }

    /// What names it on every connection, to keep while the app is closed.
    public var kept: Data? {
        try? JSONSerialization.data(withJSONObject: [
            "id": id.value, "root": root, "project": project, "name": name, "folder": folder, "branch": branch,
            "git": holdsGit, "terminals": [Int](),
        ])
    }

    /// One that was kept, to find it by in what the computer lists: it can't
    /// be asked for on any connection.
    public init?(kept: Data) {
        let decoder = JSONDecoder()
        decoder.userInfo[ProjectID.key] = UUID()
        guard let item = try? decoder.decode(Self.self, from: kept) else { return nil }
        self = item
    }
}
