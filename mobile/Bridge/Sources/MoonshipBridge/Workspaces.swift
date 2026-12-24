import Foundation

public enum WorkspaceIssue: UInt32, Error, LocalizedError, Sendable {
    case notRepo, noAccess, changed, missing, noHistory, conflict, invalid, unavailable, launch, check
    case busy, old, offline, tooMany, inProject, broken, access
    case unsaved = 18
    case full

    public var errorDescription: String? {
        switch self {
        case .notRepo: String(localized: "Choose a Terminal in a Git project to see its workspaces.")
        case .noAccess: String(localized: "Check that Moonship can create folders in your home folder.")
        case .changed: String(localized: "The folder or branch changed. Refresh before continuing.")
        case .missing: String(localized: "This folder moved or was removed. Choose another folder.")
        case .noHistory: String(localized: "Make the first commit to create a workspace.")
        case .conflict: String(localized: "This branch or folder already exists. Try another name.")
        case .invalid: String(localized: "Use a short name with letters or numbers.")
        case .unavailable: String(localized: "This agent is no longer installed. Choose another.")
        case .launch: String(localized: "Couldn’t start a session. Check the shell or agent on the computer.")
        case .check: String(localized: "Open not confirmed. Refresh Workspaces before trying again.")
        case .busy: String(localized: "The computer is busy. Try again shortly.")
        case .old: String(localized: "Update Moonship on the computer to use Workspaces.")
        case .offline: String(localized: "Reconnect to this computer to see workspaces.")
        case .tooMany: String(localized: "There are too many workspaces to display.")
        case .inProject: String(localized: "The destination is inside this project. Choose a different project.")
        case .broken: String(localized: "Couldn’t read this project. Check Git and folder access.")
        case .access: String(localized: "Couldn’t read this folder. Choose another or check its permissions.")
        case .unsaved:
            String(localized: "The folder was created but couldn’t be saved. Check Workspaces before retrying.")
        case .full: String(localized: "Projects is full. Forget a closed workspace first.")
        }
    }
}

/// Only the host creates paths, resolves an agent or chooses the Git executable.
/// The phone presents a preview and sends back the selected immutable keys.
public struct WorkspaceRequest: Sendable {
    let terminal: TerminalID
    let greeting: Greeting
    let hash: Data
    let saved: Saved?
    /// What the computer calls a new workspace. Empty where it keeps none.
    var title = ""

    struct Saved: Sendable {
        let id: ProjectID
        /// Only such a computer understands a title or tells the default
        /// branch. An earlier one refuses the whole call.
        let named: Bool
    }

    enum Selection: Sendable {
        case list
        case existing(Data, AgentSetup.Program?)
        case create(Data, String, AgentSetup.Program?)
        case folders(WorkspaceLocation, Data?)
    }
    var selection = Selection.list
    init(_ id: TerminalID, folder: String, greeting: Greeting) throws {
        guard id != 0, folder.hasPrefix("/"), !folder.utf8.contains(0) else { throw WorkspaceIssue.changed }
        terminal = id
        saved = nil
        hash = GitReview.hash(Data(folder.utf8))
        self.greeting = greeting
    }
    init(_ workspace: ProjectWorkspace, named: Bool, greeting: Greeting) {
        terminal = 0
        saved = Saved(id: workspace.id, named: named)
        hash = GitReview.hash(Data(workspace.folder.utf8))
        self.greeting = greeting
    }
    var opening: Bool {
        switch selection {
        case .list, .folders(_, nil): false
        default: true
        }
    }
    func encode(into w: inout Writer) throws {
        w.tag(46, terminal)
        w.blob(hash)
        if let saved {
            var kind: UInt32 = 4
            if saved.named {
                if case .create = selection, !title.isEmpty { kind = 5 }
                if case .list = selection { kind = 6 }
            }
            w.u32(kind)
            w.string(saved.id.value)
            w.string("")
            if kind == 5 { w.string(title) }
        }
        switch selection {
        case .list: w.u32(0)
        case .existing(let key, let agent):
            guard key.count == 32 else { throw BridgeFailure.malformed }
            w.u32(1)
            w.blob(key)
            w.string(agent?.rawValue ?? "")
        case .create(let key, let name, let agent):
            guard key.count == 32, !name.isEmpty, name.utf8.elementsEqual(WorkspaceProject.slug(name).utf8)
            else { throw WorkspaceIssue.invalid }
            w.u32(2)
            w.blob(key)
            w.string(name)
            w.string(agent?.rawValue ?? "")
        case .folders(let location, let key):
            guard location.steps.count <= 64, location.steps.allSatisfy(WorkspaceLocation.valid),
                location.steps.reduce(0, { $0 + $1.utf8.count + 1 }) <= 4096
            else { throw WorkspaceIssue.missing }
            w.u32(3)
            w.u32((location.here ? 1 : 0) | (key == nil ? 0 : 2))
            w.u32(UInt32(location.steps.count))
            for step in location.steps { w.string(step) }
            if let key {
                guard key.count == 32 else { throw WorkspaceIssue.changed }
                w.blob(key)
            }
        }
    }

    func reply(_ data: Data) throws -> (UInt8, Reader) {
        var r = Reader(data)
        let tag = try r.u8()
        if tag == 0 {
            guard let issue = WorkspaceIssue(rawValue: try r.u32()), r.available == 0 else {
                throw BridgeFailure.malformed
            }
            throw issue
        }
        return (tag, r)
    }
}

public struct Workspace: Identifiable, Hashable, Sendable {
    public let id: Data
    public let path: String
    public let branch: String
    public let head: String
    public let main: Bool
    public let current: Bool
    public let missing: Bool
    public let locked: Bool

    public var title: String { branch.isEmpty ? "HEAD · " + head.prefix(9) : branch }

    init(_ r: inout Reader) throws {
        id = try r.blob()
        path = try r.string()
        branch = try r.string()
        head = try r.string()
        let flags = try r.u32()
        guard flags <= 15, id.count == 32, path.hasPrefix("/"), !path.utf8.contains(0), path.utf8.count <= 4096,
            branch.utf8.count <= 4096, !branch.utf8.contains(0),
            head.isEmpty || ([40, 64].contains(head.utf8.count) && head.allSatisfy { $0.isASCII && $0.isHexDigit })
        else { throw BridgeFailure.malformed }
        main = flags & 1 != 0
        current = flags & 2 != 0
        missing = flags & 4 != 0
        locked = flags & 8 != 0
    }
}

public struct WorkspaceBase: Identifiable, Hashable, Sendable {
    public let id: Data
    public let name: String
    public let short: String
    public let remote: Bool
    public let current: Bool
    /// Where the project itself goes on, so where a separate task starts.
    public let main: Bool
}

extension WorkspaceBase: Decodable {
    private enum Key: String, CodingKey { case key, name, detail, short }

    /// As the branches of one of several repositories are told, in words.
    public init(from decoder: any Decoder) throws {
        let told = try decoder.container(keyedBy: Key.self)
        let name = try told.decode(String.self, forKey: .name)
        let detail = try told.decode(String.self, forKey: .detail)
        let short = try told.decode(String.self, forKey: .short)
        guard let key = Data(digits: try told.decode(String.self, forKey: .key)), key.count == 32, !name.isEmpty,
            name.utf8.count <= 4096, detail.utf8.count <= 96, short.utf8.count <= 40,
            short.allSatisfy({ $0.isASCII && $0.isHexDigit })
        else { throw BridgeFailure.malformed }
        self.init(
            id: key, name: name, short: short, remote: detail == "Remote branch", current: detail == "Current branch",
            main: detail == "Default branch")
    }
}

extension Data {
    /// The bytes that hexadecimal digits stand for, as Moonship writes them.
    init?(digits: String) {
        let digits = Array(digits.utf8)
        guard digits.count.isMultiple(of: 2),
            digits.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) })
        else { return nil }
        func half(_ digit: UInt8) -> UInt8 { digit < 58 ? digit - 48 : digit - 87 }
        self.init(stride(from: 0, to: digits.count, by: 2).map { half(digits[$0]) << 4 | half(digits[$0 + 1]) })
    }

    var digits: String { map { String(format: "%02x", $0) }.joined() }
}

public struct WorkspaceProject: Sendable {
    let call: WorkspaceRequest
    public let name: String
    public let destination: String
    public let workspaces: [Workspace]
    public let bases: [WorkspaceBase]
    public let agents: [AgentSetup.Program]

    /// Keep this byte-for-byte compatible with the host even when the user's
    /// keyboard language differs from the computer's locale.
    public static func slug(_ title: String) -> String {
        var text = ""
        var dash = false
        for scalar in title.unicodeScalars {
            guard scalar.properties.isAlphabetic || scalar.properties.numericType != nil else {
                dash = !text.isEmpty
                continue
            }
            let part = scalar.isASCII ? String(scalar).lowercased() : String(scalar)
            guard text.utf8.count + (dash ? 1 : 0) + part.utf8.count <= 64 else { break }
            if dash { text += "-" }
            text += part
            dash = false
        }
        return text
    }

    /// A name as the computer keeps it, without the space around it, or nil
    /// where it would refuse it.
    public static func title(_ text: String) -> String? {
        let scalars = text.unicodeScalars
        guard let first = scalars.firstIndex(where: { !$0.properties.isWhitespace }),
            let last = scalars.lastIndex(where: { !$0.properties.isWhitespace })
        else { return nil }
        let title = String(String.UnicodeScalarView(scalars[first...last]))
        return title.unicodeScalars.contains(where: unseen) || title.utf8.count > 512 ? nil : title
    }

    /// Breaks a line or turns its direction without showing anything.
    static func unseen(_ scalar: Unicode.Scalar) -> Bool {
        scalar.properties.generalCategory == .control || (0x2028...0x202e).contains(scalar.value)
            || (0x2066...0x2069).contains(scalar.value)
    }

    /// The names that branches of this project already stand for.
    var taken: Set<String> {
        let branches = workspaces.map(\.branch) + bases.lazy.filter { !$0.remote }.map(\.name)
        return Set(branches.compactMap { $0.hasPrefix("ms/") ? String($0.dropFirst(3)) : nil })
    }

    public func conflict(_ slug: String) -> Bool {
        let name = "ms/" + slug
        return workspaces.contains { $0.branch == name } || bases.contains { !$0.remote && $0.name == name }
    }

    /// Compare complete path components in the host's byte representation.
    public func owner(of folder: String) -> Workspace? {
        let path = folder.utf8
        return workspaces.lazy.filter { row in
            guard !row.missing, path.starts(with: row.path.utf8) else { return false }
            return row.path == "/" || path.count == row.path.utf8.count
                || path.dropFirst(row.path.utf8.count).first == 47
        }.max { $0.path.utf8.count < $1.path.utf8.count }
    }

    public func shortPath(_ path: String) -> String {
        guard let range = destination.range(of: "/Moonship Workspaces/", options: .backwards) else { return path }
        let home = destination[..<range.lowerBound] + "/"
        return path.hasPrefix(home) ? "~/" + path.dropFirst(home.count) : path
    }
}

public struct WorkspaceLocation: Sendable, Hashable {
    public let here: Bool
    public let steps: [String]
    public init(here: Bool = false) {
        self.here = here
        self.steps = []
    }
    private init(here: Bool, steps: [String]) {
        self.here = here
        self.steps = steps
    }
    public func inside(_ part: String) -> Self { Self(here: here, steps: steps + [part]) }
    public var parent: Self? { steps.isEmpty ? nil : Self(here: here, steps: Array(steps.dropLast())) }
    static func valid(_ part: String) -> Bool {
        !part.isEmpty && !part.hasPrefix(".") && !part.contains("/") && !part.utf8.contains(0) && part.utf8.count <= 255
    }
}

public struct WorkspaceFolders: Sendable {
    let call: WorkspaceRequest
    let stamp: Data
    public let location: WorkspaceLocation
    public let path: String
    public let project: Bool
    public let limited: Bool
    public let rows: [Row]
    public struct Row: Identifiable, Sendable {
        public let name: String
        public let project: Bool
        public var id: Data { Data(name.utf8) }
    }
}

public enum WorkspaceResult: Sendable {
    case opened(TerminalID)
    case created(Workspace)
    /// Another workspace of the same folder. Its terminal did not start.
    case saved
}

extension WorkspaceRequest {
    @concurrent func project(_ data: Data) async throws -> WorkspaceProject {
        let (tag, reader) = try reply(data)
        guard tag == 1, case .list = selection else { throw BridgeFailure.malformed }
        var r = reader
        let name = try r.string()
        let destination = try r.string()
        guard name.utf8.count <= 4096, destination.hasPrefix("/"), destination.utf8.count <= 8192,
            !destination.utf8.contains(0)
        else { throw BridgeFailure.malformed }
        var seen = Set<Data>()
        var rows = [Workspace]()
        for _ in 0..<(try r.count(limit: 512, stride: 52)) {
            try Task.checkCancellation()
            let row = try Workspace(&r)
            guard seen.insert(row.id).inserted else { throw BridgeFailure.malformed }
            rows.append(row)
        }
        guard rows.count(where: { $0.current }) == 1 else { throw BridgeFailure.malformed }
        var bases = [WorkspaceBase]()
        for _ in 0..<(try r.count(limit: 201, stride: 57)) {
            let key = try r.blob()
            let name = try r.string()
            let detail = try r.string()
            let short = try r.string()
            guard key.count == 32, seen.insert(key).inserted, name.utf8.count <= 4096,
                detail.utf8.count <= 96, short.utf8.count == 9, short.allSatisfy({ $0.isASCII && $0.isHexDigit })
            else { throw BridgeFailure.malformed }
            bases.append(
                .init(
                    id: key, name: name, short: short, remote: detail == "Remote branch", current: bases.isEmpty,
                    main: detail == "Default branch"))
        }
        var agents = [AgentSetup.Program]()
        for _ in 0..<(try r.count(limit: AgentSetup.Program.allCases.count, stride: 4)) {
            guard let a = AgentSetup.Program(rawValue: try r.string()), !agents.contains(a) else {
                throw BridgeFailure.malformed
            }
            agents.append(a)
        }
        guard r.available == 0 else { throw BridgeFailure.malformed }
        return .init(call: self, name: name, destination: destination, workspaces: rows, bases: bases, agents: agents)
    }
    @concurrent func folders(_ data: Data) async throws -> WorkspaceFolders {
        let (tag, reader) = try reply(data)
        guard tag == 4, case .folders(let location, nil) = selection else { throw BridgeFailure.malformed }
        var r = reader
        let stamp = try r.blob()
        let path = try r.string()
        let flags = try r.u32()
        guard flags <= 3, stamp.count == 32, path.hasPrefix("/"), !path.utf8.contains(0), path.utf8.count <= 4096 else {
            throw BridgeFailure.malformed
        }
        var seen = Set<Data>()
        var rows = [WorkspaceFolders.Row]()
        for _ in 0..<(try r.count(limit: 2048, stride: 8)) {
            try Task.checkCancellation()
            let name = try r.string()
            let marker = try r.u32()
            guard marker <= 1, WorkspaceLocation.valid(name), seen.insert(Data(name.utf8)).inserted else {
                throw BridgeFailure.malformed
            }
            rows.append(.init(name: name, project: marker == 1))
        }
        guard r.available == 0 else { throw BridgeFailure.malformed }
        return .init(
            call: self, stamp: stamp, location: location, path: path, project: flags & 1 != 0, limited: flags & 2 != 0,
            rows: rows)
    }
    func result(_ data: Data) throws -> WorkspaceResult {
        let (tag, reader) = try reply(data)
        var r = reader
        switch tag {
        case 2 where opening:
            let id = try r.u32()
            guard id != 0, r.available == 0 else { throw WorkspaceIssue.check }
            return .opened(id)
        case 3:
            guard case .create(_, let name, _) = selection else { throw WorkspaceIssue.check }
            let row = try Workspace(&r)
            guard r.available == 0, row.branch == "ms/" + name else { throw WorkspaceIssue.check }
            return .created(row)
        default: throw WorkspaceIssue.check
        }
    }
}

extension Bridge {
    private func workspaceReply(_ call: WorkspaceRequest) async throws -> Data {
        if let saved = call.saved, saved.id.connection != projectConnection { throw WorkspaceIssue.changed }
        guard greeting == call.greeting else { throw BridgeFailure.changedKeeper }
        guard ready else { throw WorkspaceIssue.offline }
        do {
            guard case .workspace(let data) = try await request(.workspace(call)) else { throw BridgeFailure.malformed }
            return data
        } catch {
            if call.opening { throw WorkspaceIssue.check }
            if case BridgeFailure.ended = error { throw WorkspaceIssue.old }
            if case BridgeFailure.remote("malformed request") = error { throw WorkspaceIssue.old }
            throw error
        }
    }
    public func workspaces(terminal: TerminalID, in folder: String) async throws -> WorkspaceProject {
        guard let greeting else { throw BridgeFailure.disconnected }
        let call = try WorkspaceRequest(terminal, folder: folder, greeting: greeting)
        return try await call.project(workspaceReply(call))
    }
    /// Listing branches never launches a terminal. Both confirmation and
    /// creation stay on the connection that supplied the workspace.
    /// `named` is what this connection's own list said of the computer.
    public func workspaces(
        in workspace: ProjectWorkspace, named: Bool = false
    ) async throws -> WorkspaceProject {
        guard let greeting else { throw BridgeFailure.disconnected }
        let call = WorkspaceRequest(workspace, named: named, greeting: greeting)
        return try await call.project(workspaceReply(call))
    }
    public func workspaceFolders(terminal: TerminalID, in folder: String, at location: WorkspaceLocation) async throws
        -> WorkspaceFolders
    {
        guard let greeting else { throw BridgeFailure.disconnected }
        var call = try WorkspaceRequest(terminal, folder: folder, greeting: greeting)
        call.selection = .folders(location, nil)
        return try await call.folders(workspaceReply(call))
    }
    private func launchWorkspace(_ call: WorkspaceRequest) async throws -> WorkspaceResult {
        let data = try await workspaceReply(call)
        do { return try call.result(data) } catch let problem as WorkspaceIssue { throw problem } catch {
            throw WorkspaceIssue.check
        }
    }
    public func openFolder(_ folders: WorkspaceFolders) async throws -> WorkspaceResult {
        var call = folders.call
        call.selection = .folders(folders.location, folders.stamp)
        return try await launchWorkspace(call)
    }
    public func openWorkspace(_ workspace: Workspace, in project: WorkspaceProject, agent: AgentSetup.Program? = nil)
        async throws -> WorkspaceResult
    {
        guard !workspace.missing, project.workspaces.contains(workspace) else { throw WorkspaceIssue.missing }
        if let agent, !project.agents.contains(agent) { throw WorkspaceIssue.unavailable }
        var call = project.call
        call.selection = .existing(workspace.id, agent)
        return try await launchWorkspace(call)
    }
    public func newWorkspace(
        _ title: String, in project: WorkspaceProject, from base: WorkspaceBase, agent: AgentSetup.Program? = nil
    ) async throws -> WorkspaceResult {
        let name = WorkspaceProject.slug(title)
        guard !name.isEmpty else { throw WorkspaceIssue.invalid }
        guard !project.conflict(name) else { throw WorkspaceIssue.conflict }
        guard project.bases.contains(base) else { throw WorkspaceIssue.changed }
        if let agent, !project.agents.contains(agent) { throw WorkspaceIssue.unavailable }
        var call = project.call
        if call.saved?.named == true {
            guard let title = WorkspaceProject.title(title) else { throw WorkspaceIssue.invalid }
            call.title = title
        }
        call.selection = .create(base.id, name, agent)
        return try await launchWorkspace(call)
    }
}
