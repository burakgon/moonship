import Foundation

public typealias TerminalID = UInt32

public enum BridgeFailure: Error, LocalizedError, Equatable, Sendable {
    case malformed, incompatible
    /// The key a computer shows is not one it is known by: its fingerprint,
    /// and its kind by the name SSH gives it.
    case hostKey(String, kind: String = "")
    case authentication, changedDevice, changedKeeper
    case ended, timeout, overflow, disconnected
    case remote(String)

    public var errorDescription: String? {
        switch self {
        case .malformed: String(localized: "Invalid data from the computer.")
        case .incompatible:
            String(localized: "Moonship could not start there. Check that it is installed on this computer.")
        case .authentication: String(localized: "Signing in failed. Check the account and the password.")
        // Whoever has to look into it finds the keys on the computer's own page.
        case .hostKey, .changedDevice:
            String(
                localized:
                    "Another computer answers there, or it was set up anew. If you set it up anew, remove it here and add it again."
            )
        case .changedKeeper:
            String(localized: "Moonship restarted on this computer. Choose it again to see its new Terminals.")
        case .ended: String(localized: "The computer closed the connection.")
        case .timeout: String(localized: "The computer did not answer in time.")
        case .overflow: String(localized: "Too much data in flight. No input was replayed.")
        case .disconnected: String(localized: "The computer is not connected. Your command was not sent.")
        case .remote(let message): message
        }
    }
}

public enum Side: UInt32, Sendable, CaseIterable, Identifiable {
    case left, right, up, down
    public var id: Self { self }
}

public indirect enum Pane: Sendable, Equatable, Codable {
    case terminal(TerminalID)
    case split(horizontal: Bool, children: [Pane], weights: [UInt64])

    public var ids: [TerminalID] {
        switch self {
        case .terminal(let id): [id]
        case .split(_, let parts, _): parts.flatMap(\.ids)
        }
    }
}

public struct Sidebar: Sendable, Equatable {
    public var rows: [Pane] = []
    public var pins: Set<TerminalID> = []
    public var unseen: Set<TerminalID> = []
    public var parents: [TerminalID: TerminalID] = [:]
    public var focus: TerminalID?
    public var inboxRevision: UInt64 = 0
    public var projectsRevision: UInt64 = 0
    /// The Terminals whose program is a chat, with the chat's id.
    public var chats: [TerminalID: String] = [:]
    /// The Terminals whose program's conversation can be shown as a chat
    /// while the program goes on (0.19), with the agent's session: `Chat`
    /// opens it as for a chat.
    public var talks: [TerminalID: String] = [:]
    /// The frame carries `talks`: the computer follows conversations (0.19).
    public var follows = false
    /// Since which second the agent in a Terminal works, waits, rests or is
    /// gone, by the computer's clock (0.24): none where that is not known.
    public var since: [TerminalID: UInt64] = [:]
    /// That clock when the computer told this; 0 from a computer of before.
    public var clock: UInt64 = 0
    /// The Terminals started through a profile that is not their agent's
    /// own, with the profile's id (0.25): `claude@work`.
    public var profiles: [TerminalID: String] = [:]
    /// The computer is kept awake while its agents work (0.26).
    public var awake = false
    /// What the list tells since 0.29: the rows a person put away, the
    /// workspaces muted, how the notifications changed and how many are
    /// unread. Nil from a computer of before, or one that holds none of it.
    public var list: ListState?
    /// The updates it keeps (0.42.2), as they stand now; none where there are
    /// none.
    public var updates: [UpdateEntry] = []
    public init() {}

    public var ordered: [TerminalID] {
        let children = Dictionary(grouping: parents.keys.sorted(), by: { parents[$0] })
        var result = [TerminalID]()
        var stack = Array(rows.flatMap(\.ids).reversed())
        while let id = stack.popLast() {
            result.append(id)
            if let branch = children[id] { stack.append(contentsOf: branch.reversed()) }
        }
        return result
    }
}

public struct Facts: Sendable, Equatable, Identifiable {
    public var id: TerminalID
    public var title = "", program = "", status = "", kind = "", app = "", message = ""
    public var folder = "", name = ""
    public var exitStatus: Int32?
    public var marks: UInt64 = 0
    public var questions: UInt32 = 0
    public var questionRevision: UInt64 = 0
    /// What one of these is about (0.52), in the agent's words, and whether its person is to do that
    /// elsewhere, not to answer it in the chat.
    public var asksFor = "", elsewhere = false
    public var inferred = false, conversation = false
    /// How its agent stands with sleep.
    public var sleep = Sleep.untold
    /// What is said with that: the last words of one that sleeps, why
    /// another did not wake or cannot sleep now.
    public var sleepSays = ""
    public init(id: TerminalID) { self.id = id }

    public var attentionStatus: String {
        questions > 0 && exitStatus == nil ? "blocked" : status
    }
    public var attentionKind: String {
        if status == "blocked" && (kind == "permission" || kind == "auth") { return kind }
        return questions > 0 && exitStatus == nil ? "question" : kind
    }
    public var needsAttention: Bool { exitStatus == nil && ["blocked", "done", "error"].contains(attentionStatus) }

    /// What an agent's row says while its shell holds it stopped, as Ctrl-Z
    /// leaves it (0.29, `core::STOPPED_JOB`).
    public static let stoppedJob = "Stopped with Ctrl-Z · type fg"

    /// Whether its agent is a job its shell holds stopped until `fg` brings
    /// it back: it is there, takes no words, and nothing rings for it.
    public var stopped: Bool { exitStatus == nil && status == "idle" && message == Self.stoppedJob }
}

public struct Turn: Sendable, Equatable, Identifiable {
    public enum State: UInt32, Sendable {
        case running, answered, failed, cancelled, queued, needsInput, paused, clarified, stopping
    }
    public let id: String
    public let terminal, number, depth: UInt32
    public let isUser, unread, ran, shortened: Bool
    public let parent: TerminalID
    public let agent, model: String
    public let task: Bool
    public let question, key, folder: String
    public let state: State
    public let answer: String
}

public struct Position: Sendable, Equatable, Comparable {
    public var row: UInt64
    public var col: UInt32
    public init(_ row: UInt64, _ col: UInt32) {
        self.row = row
        self.col = col
    }
    public static func < (lhs: Self, rhs: Self) -> Bool { (lhs.row, lhs.col) < (rhs.row, rhs.col) }
}

public struct Match: Sendable, Equatable {
    public let first, last: Position
    public let index, total: UInt32
    public init(first: Position, last: Position, index: UInt32, total: UInt32) {
        self.first = first
        self.last = last
        self.index = index
        self.total = total
    }
}

public struct WindowSize: Sendable, Equatable {
    public let columns, rows, cellWidth, cellHeight: UInt16
    public let colors: [UInt32]

    public init(columns: UInt16, rows: UInt16, cellWidth: UInt16, cellHeight: UInt16, colors: [UInt32]) {
        self.columns = columns
        self.rows = rows
        self.cellWidth = cellWidth
        self.cellHeight = cellHeight
        self.colors = colors
    }

    func resize(_ id: TerminalID) -> Request { .resize(id, columns, rows, cellWidth, cellHeight, colors) }
}

public enum Request: Sendable {
    case open([String], String)
    /// The same in a workspace named by its row, with its folder: several
    /// may share one folder.
    case openIn(ProjectID, [String], String)
    case beside(TerminalID, Side, String)
    case helper(TerminalID, [String], String, focus: Bool = true)
    case write(TerminalID, Data)
    case attach(TerminalID)
    case resize(TerminalID, UInt16, UInt16, UInt16, UInt16, [UInt32])
    case present(TerminalID, WindowSize?, claim: Bool)
    case scroll(TerminalID, UInt64)
    /// What Claude Code would show on a screen of so many rows, at the place where it stands
    /// (0.54): it keeps what is above its screen to itself. An older computer calls it malformed.
    case above(TerminalID, UInt16)
    case sidebar
    case focus(TerminalID)
    case focused(TerminalID, Bool)
    case join(TerminalID, TerminalID, Side)
    case divide(TerminalID, Side, UInt32)
    case balance(TerminalID)
    case tab(TerminalID, UInt32)
    case move(TerminalID, UInt32)
    case rename(TerminalID, String)
    case pin(TerminalID, Bool)
    case close(TerminalID, [TerminalID])
    case foreground(TerminalID)
    case find(TerminalID, String, Position, Bool)
    case copy(TerminalID, Position, Position, UInt32)
    case motion(TerminalID, Position, UInt32, UInt32, String)
    case copyFind(TerminalID, Position, String, Bool)
    case clear(TerminalID)
    case text(TerminalID)
    case programs
    case models(String)
    /// The version of the computer's Moonship, "0.30.1": a Core of 0.29 and
    /// later answers it; asked of no older one.
    case coreVersion
    /// The computer's profiles anew, or with `set ID KEY VALUE` one changed
    /// first (0.25).
    case profiles([String])
    /// What the plan behind a profile has left; `fresh`: not a reading of
    /// the last minutes (0.25).
    case usage(String, fresh: Bool)
    /// The version of a profile's agent and the newest there is (0.26), or of
    /// Moonship itself (0.47); `fresh`: not what was read in the last hour.
    /// Asked of a computer that says it tells them: one of before ends the
    /// talk at it.
    case versions(String, fresh: Bool)
    /// The updates the computer keeps (0.42.2): `list`, `start ORDER…`, and by
    /// an update's number `now`, `out`, `again`, `away` and `show`. Since 0.47
    /// `by-itself moonship|agents install|check`: what it does of itself.
    case updates([String])
    /// How Moonship is set up in the agents of the computer, or what the
    /// person wants of it (0.43): `yes later` of all of them, `put PROFILE`.
    /// Asked of a computer whose list tells it.
    case setup([String])
    /// Talking that is heard there (0.30): `offers`, who hears; `hear SERVICE MODEL LANGUAGE` with a
    /// recording. A person's alone, as the two below.
    case voice([String], Data)
    /// The computer's own models: `models`; `listen MODEL LANGUAGE 0`, after which its stream takes sound
    /// and gives words.
    case hear([String])
    case sound(Data)
    /// Whether the computer has simulators or emulators, and which of them run
    /// (0.61): a look that begins nothing there. One of before ends the talk
    /// at it.
    case devices
    case review(GitReview)
    case workspace(WorkspaceRequest)
    case projects(ProjectRequest)
    case document(ProjectFileRequest)
    case restore
    /// The chat of a Terminal (request 59); the stream then carries its lines.
    case chat(TerminalID)
    /// The list's marks and the notifications (0.29, tag 130): `rows`,
    /// `notifications`, `done ROW`, `snooze ROW +SECONDS`, `archive ROW`,
    /// `restore ROW`, `read NUMBER|all`, `unread NUMBER`. Answered as text.
    case list([String])
    /// A Terminal's agent goes on as a chat; answered `Opened` with the new
    /// tab, which takes the old one's place.
    case asChat(TerminalID)
    case ask(parent: TerminalID, agent: String, model: String, task: Bool, text: String, key: String)
    case askTab(parent: TerminalID, agent: String, model: String, task: Bool, text: String, key: String)
    case history(String)
    case agentOverview
    case agentTurn(String)
    case humanReply(TerminalID, String, String, String)
    case continueConversation(parent: TerminalID, receipt: String, task: Bool, text: String, key: String)
    case dismissQuestions(TerminalID, UInt64)
    case inbox(TerminalID)
    case reply(TerminalID, String, String, String)
    case resume(TerminalID, String)
    case cancel(TerminalID, String, Bool)
    case collected(String)

    public func encode() throws -> Data {
        var w = Writer()
        switch self {
        case .open(let argv, let cwd):
            w.tag(1)
            w.launch(argv, cwd)
        case .openIn(let workspace, let argv, let cwd):
            w.tag(58)
            w.string(workspace.word)
            w.launch(argv, cwd)
        case .write(let id, let bytes):
            w.tag(4, id)
            w.blob(bytes)
        case .resize(let id, let cols, let rows, let width, let height, let colors):
            w.tag(8, id, UInt32(cols) << 16 | UInt32(rows), UInt32(width) << 16 | UInt32(height))
            if colors.count == 3 { for color in colors { w.u32(color) } }
        case .present(let id, let size, let claim):
            w.tag(42, id)
            if let size {
                guard size.colors.count == 3, size.columns > 0, size.rows > 0,
                    size.cellWidth > 0, size.cellHeight > 0
                else { throw BridgeFailure.malformed }
                w.flag(claim)
                w.u32(UInt32(size.columns) << 16 | UInt32(size.rows))
                w.u32(UInt32(size.cellWidth) << 16 | UInt32(size.cellHeight))
                for color in size.colors { w.u32(color) }
            }
        case .attach(let id): w.tag(9, id)
        case .scroll(let id, let top):
            w.tag(11, id)
            w.u64(top)
        case .above(let id, let rows): w.tag(77, id, UInt32(rows))
        case .join(let id, let other, let side): w.tag(13, id, other, side.rawValue)
        case .tab(let id, let at): w.tag(14, id, at)
        case .move(let id, let at): w.tag(15, id, at)
        case .pin(let id, let on): w.tag(16, id, on ? 1 : 0)
        case .focus(let id): w.tag(18, id)
        case .sidebar: w.tag(19)
        case .divide(let id, let side, let at): w.tag(20, id, side.rawValue, at)
        case .focused(let id, let on): w.tag(21, id, on ? 1 : 0)
        case .foreground(let id): w.tag(22, id)
        case .restore:
            w.tag(23)
            w.launch([], "")
        case .chat(let id):
            // Then `inside`: 0, a person's client, never a program in a Terminal.
            w.tag(59, id, 0)
        case .asChat(let id):
            w.tag(60, id)
        case .find(let id, let query, let from, let back):
            w.tag(25, id)
            w.string(query)
            w.position(from)
            w.flag(back)
            w.flag(true)
        case .clear(let id): w.tag(26, id)
        case .beside(let id, let side, let cwd):
            w.tag(27, id, side.rawValue)
            w.launch([], cwd)
        case .text(let id): w.tag(28, id)
        case .rename(let id, let title):
            w.tag(29, id)
            w.string(title)
        case .balance(let id): w.tag(30, id)
        case .motion(let id, let from, let motion, let count, let text):
            w.tag(31, id)
            w.position(from)
            w.u32(motion)
            w.u32(count)
            w.string(text)
        case .copy(let id, let from, let to, let shape):
            w.tag(32, id)
            w.position(from)
            w.position(to)
            w.u32(shape)
        case .copyFind(let id, let from, let text, let back):
            w.tag(33, id)
            w.position(from)
            w.string(text)
            w.flag(back)
        case .helper(let id, let argv, let cwd, let focus):
            w.tag(34, id)
            w.launch(argv, cwd)
            w.flag(focus)
        case .close(let id, let helpers):
            w.tag(35, id)
            for helper in helpers { w.u32(helper) }
        case .programs: w.tag(39)
        case .ask(let parent, let agent, let model, let task, let text, let key),
            .askTab(let parent, let agent, let model, let task, let text, let key):
            if case .askTab = self { w.tag(40, 15, parent) } else { w.tag(40, 1, parent) }
            w.string(agent)
            w.string(model)
            w.flag(task)
            w.string(text)
            w.string(key)
            w.string("")
            w.u32(0)
        case .agentOverview: w.tag(40, 14)
        case .dismissQuestions(let id, let revision):
            guard id > 0, revision != 0 else { throw BridgeFailure.malformed }
            w.tag(49, id)
            w.u64(revision)
        case .history(let receipt), .agentTurn(let receipt):
            w.tag(40, 2)
            w.string(receipt)
            if case .history = self { w.flag(true) } else { w.flag(false) }
        case .reply(let parent, let receipt, let text, let key),
            .humanReply(let parent, let receipt, let text, let key):
            if case .humanReply = self { w.tag(40, 18, parent) } else { w.tag(40, 7, parent) }
            w.string(receipt)
            w.string(text)
            w.string(key)
        case .continueConversation(let parent, let receipt, let task, let text, let key):
            guard parent != 0, !receipt.isEmpty, !key.isEmpty else { throw BridgeFailure.malformed }
            w.tag(40, 20, parent)
            w.string(receipt)
            w.flag(task)
            w.string(text)
            w.string(key)
        case .resume(let parent, let receipt):
            w.tag(40, 8, parent)
            w.string(receipt)
        case .cancel(let parent, let receipt, let queued):
            w.tag(40, 9, parent)
            w.string(receipt)
            w.flag(queued)
        case .inbox(let parent): w.tag(40, 11, parent)
        case .collected(let receipt):
            w.tag(40, 12)
            w.string(receipt)
        case .review(let call):
            call.encode(into: &w)
        case .document(let call):
            try call.encode(into: &w)
        case .workspace(let call):
            try call.encode(into: &w)
        case .projects(let call):
            w.tag(56, UInt32(call.args.count))
            for value in call.args { w.string(value) }
            guard w.data.count <= 32 << 10 else { throw BridgeFailure.overflow }
        case .models(let agent):
            w.tag(41)
            w.string(agent)
        case .coreVersion:
            w.tag(69)
        case .profiles(let words):
            w.tag(62, UInt32(words.count))
            for word in words { w.string(word) }
        case .list(let words):
            w.tag(130, UInt32(words.count))
            for word in words { w.string(word) }
            guard w.data.count <= 8 << 10 else { throw BridgeFailure.overflow }
        case .usage(let profile, let fresh):
            w.tag(64)
            w.string(profile)
            w.flag(fresh)
        case .versions(let profile, let fresh):
            w.tag(65)
            w.string(profile)
            w.flag(fresh)
        case .updates(let words):
            w.tag(131, UInt32(words.count))
            for word in words { w.string(word) }
        case .setup(let words):
            w.tag(132, UInt32(words.count))
            for word in words { w.string(word) }
        case .voice(let words, let recording):
            w.tag(75, UInt32(words.count))
            for word in words { w.string(word) }
            w.blob(recording)
        case .hear(let words):
            w.tag(140, UInt32(words.count))
            for word in words { w.string(word) }
        case .sound(let bytes):
            w.tag(141)
            w.blob(bytes)
        case .devices: w.tag(78, 1)
        }
        guard w.data.count <= 16 << 20 else { throw BridgeFailure.overflow }
        return Data(little: UInt32(w.data.count)) + w.data
    }
}

public enum Reply: Sendable, Equatable {
    case opened(TerminalID)
    case done
    case failed(String)
    case output(Data)
    case exited(Int32)
    case attached(UInt16, UInt16, UInt64)
    case scroll(top: UInt64, start: UInt64, end: UInt64, bytes: Data)
    /// The rows of a taller screen of the same program, without what is linked and drawn in them.
    case above(UInt16, UInt16, Data)
    case numbered(UInt64)
    case sidebar(Sidebar)
    case facts(Facts)
    case foreground(String, Bool)
    case restored([TerminalID])
    case match(Match?)
    case text(String)
    case moved(Position, UInt64)
    case turns([Turn])
    case review(Data)
    case workspace(Data)
    case projects(Data)
    case document(Data)
    /// Bytes of a chat stream, as they came.
    case chat(Data)

    public static func decode(_ data: Data) throws -> Self {
        var r = Reader(data)
        switch try r.u8() {
        case 1: return .opened(try r.u32())
        case 3: return .done
        case 4: return .failed(try r.string())
        case 6: return .output(try r.blob())
        case 7: return .exited(Int32(bitPattern: try r.u32()))
        case 8:
            let size = try r.u32()
            let len = try r.u64()
            let columns = UInt16(size >> 16)
            let rows = UInt16(truncatingIfNeeded: size)
            guard 1...1024 ~= columns, 1...512 ~= rows, len <= 256 << 20 else { throw BridgeFailure.malformed }
            return .attached(columns, rows, len)
        case 11:
            let top = try r.u64()
            let start = try r.u64()
            let end = try r.u64()
            guard start <= top, top <= end, end <= UInt64(Int64.max) / 2 else { throw BridgeFailure.malformed }
            return try .scroll(top: top, start: start, end: end, bytes: r.blob())
        case 12:
            let row = try r.u64()
            guard row <= UInt64(Int64.max) / 2 else { throw BridgeFailure.malformed }
            return .numbered(row)
        case 13: return .sidebar(try r.sidebar())
        case 14:
            var f = Facts(id: try r.u32())
            f.title = try r.string()
            f.program = try r.string()
            let ended = try r.flag()
            let code = try r.u32()
            f.exitStatus = ended ? Int32(bitPattern: code) : nil
            f.status = try r.string()
            f.kind = try r.string()
            // While its program runs, how its agent stands with sleep is in
            // the place of the exit status, and what is said with that in
            // the kind's, which only a question needs.
            if !ended, code > 0 {
                f.sleep = Sleep(rawValue: code) ?? .untold
                (f.sleepSays, f.kind) = f.status == "blocked" ? (Sleep.asks, f.kind) : (f.kind, "")
            }
            f.app = try r.string()
            f.message = try r.string()
            f.marks = try r.u64()
            if r.available > 0 { f.inferred = try r.flag() }
            if r.available > 0 { f.folder = try r.string() }
            if r.available > 0 { f.name = try r.string() }
            if r.available > 0 { f.conversation = try r.flag() }
            if r.available > 0 {
                f.questions = try r.u32()
                f.questionRevision = try r.u64()
                guard (1...128).contains(f.questions), f.questionRevision != 0 else { throw BridgeFailure.malformed }
                if r.available > 0 {
                    f.elsewhere = try r.u32() == 1
                    f.asksFor = try r.string()
                }
            }
            return .facts(f)
        case 15: return try .foreground(r.string(), r.flag())
        case 16: return .restored(try r.ids())
        case 17:
            guard try r.flag() else { return .match(nil) }
            let first = try r.position()
            let last = try r.position()
            return try .match(.init(first: first, last: last, index: r.u32(), total: r.u32()))
        case 18: return .text(try r.string())
        case 19:
            let p = try r.position()
            let start = try r.u64()
            guard start <= p.row, p.row <= UInt64(Int64.max) / 2, p.col < 1024 else { throw BridgeFailure.malformed }
            return .moved(p, start)
        case 22:
            let count = try r.count(limit: 64)
            return .turns(try (0..<count).map { _ in try r.turn() })
        case 28:
            let size = try r.u32()
            let (columns, rows) = (UInt16(size >> 16), UInt16(truncatingIfNeeded: size))
            guard 1...1024 ~= columns, 1...512 ~= rows else { throw BridgeFailure.malformed }
            return .above(columns, rows, try r.blob())
        default: throw BridgeFailure.malformed
        }
    }
}

extension Data {
    init<T: FixedWidthInteger>(little value: T) {
        self = Swift.withUnsafeBytes(of: value.littleEndian) { Data($0) }
    }

    func little<T: FixedWidthInteger>(_ type: T.Type, at offset: Int) -> T {
        withUnsafeBytes { T(littleEndian: $0.loadUnaligned(fromByteOffset: offset, as: T.self)) }
    }
}

struct Writer {
    var data = Data()
    mutating func tag(_ tag: UInt8, _ values: UInt32...) {
        data.append(tag)
        for v in values { u32(v) }
    }
    mutating func u32(_ v: UInt32) { data.append(Data(little: v)) }
    mutating func u64(_ v: UInt64) { data.append(Data(little: v)) }
    mutating func flag(_ v: Bool) { u32(v ? 1 : 0) }
    mutating func blob(_ bytes: Data) {
        u32(UInt32(clamping: bytes.count))
        data.append(bytes)
    }
    mutating func string(_ s: String) { blob(Data(s.utf8)) }
    mutating func position(_ p: Position) {
        u64(p.row)
        u32(p.col)
    }
    mutating func launch(_ argv: [String], _ cwd: String) {
        u32(UInt32(clamping: argv.count))
        for arg in argv { string(arg) }
        string(cwd)
        u32(0)
    }
}

struct Reader {
    let data: Data
    var offset = 0
    var available: Int { data.count - offset }
    init(_ data: Data) { self.data = data }

    mutating func integer<T: FixedWidthInteger>() throws -> T {
        let n = MemoryLayout<T>.size
        guard available >= n else { throw BridgeFailure.malformed }
        defer { offset += n }
        return data.little(T.self, at: offset)
    }
    mutating func u8() throws -> UInt8 { try integer() }
    mutating func u32() throws -> UInt32 { try integer() }
    mutating func u64() throws -> UInt64 { try integer() }
    mutating func flag() throws -> Bool { try u32() != 0 }
    mutating func position() throws -> Position { try .init(u64(), u32()) }

    mutating func count(limit: Int = 65536, stride: Int = 1) throws -> Int {
        let n = Int(try u32())
        guard n <= limit, n <= available / stride else { throw BridgeFailure.malformed }
        return n
    }

    mutating func ids() throws -> [UInt32] { try (0..<count(stride: 4)).map { _ in try u32() } }

    mutating func blob() throws -> Data {
        let n = try count(limit: 64 << 20)
        let i = data.startIndex + offset
        offset += n
        return data.subdata(in: i..<(i + n))
    }

    mutating func string() throws -> String {
        guard let s = String(data: try blob(), encoding: .utf8) else { throw BridgeFailure.malformed }
        return s
    }

    mutating func pane(_ depth: Int) throws -> Pane {
        guard depth <= 64 else { throw BridgeFailure.malformed }
        let kind = try u32()
        if kind == 0 { return .terminal(try u32()) }
        let n = try count(stride: 16)
        guard kind <= 2, n >= 2 else { throw BridgeFailure.malformed }
        var children: [Pane] = []
        var weights: [UInt64] = []
        for _ in 0..<n {
            children.append(try pane(depth + 1))
            let weight = try u64()
            guard weight > 0 else { throw BridgeFailure.malformed }
            weights.append(weight)
        }
        return .split(horizontal: kind == 1, children: children, weights: weights)
    }

    mutating func sidebar() throws -> Sidebar {
        var layout = Sidebar()
        let rows = try (0..<count(stride: 8)).map { _ in try pane(0) }
        let all = rows.flatMap(\.ids)
        let ids = Set(all)
        guard all.count == ids.count else { throw BridgeFailure.malformed }
        layout.pins = Set(try self.ids())
        layout.unseen = Set(try self.ids())
        for _ in 0..<(try count(stride: 8)) {
            let child = try u32()
            let parent = try u32()
            guard child > parent, ids.contains(child), ids.contains(parent),
                layout.parents.updateValue(parent, forKey: child) == nil
            else { throw BridgeFailure.malformed }
        }
        layout.rows = rows.filter { row in
            if case .terminal(let id) = row { return layout.parents[id] == nil }
            return true
        }
        let focus = try u32()
        layout.focus = focus > 0 ? focus - 1 : nil
        if available > 0 { layout.inboxRevision = try u64() }
        if available > 0 { layout.projectsRevision = try u64() }
        if available > 0 {
            for _ in 0..<(try count(stride: 8)) {
                let id = try u32()
                let chat = try string()
                guard ids.contains(id), layout.chats.updateValue(chat, forKey: id) == nil else {
                    throw BridgeFailure.malformed
                }
            }
        }
        if available > 0 {
            layout.follows = true
            for _ in 0..<(try count(stride: 8)) {
                let id = try u32()
                let session = try string()
                guard ids.contains(id), layout.chats[id] == nil, layout.talks.updateValue(session, forKey: id) == nil
                else { throw BridgeFailure.malformed }
            }
        }
        // Since when each agent is as it is, and the clock that says so (0.24).
        if available > 0 {
            for _ in 0..<(try count(stride: 12)) {
                let id = try u32()
                let since = try u64()
                // One the list hasn't is gone already: the rest still holds.
                guard ids.contains(id) else { continue }
                guard layout.since.updateValue(since, forKey: id) == nil else { throw BridgeFailure.malformed }
            }
            layout.clock = try u64()
        }
        // The Terminals started through another profile than their agent's
        // own (0.25). What comes after them is of a computer to come.
        if available > 0 {
            for _ in 0..<(try count(stride: 8)) {
                let id = try u32()
                let profile = try string()
                guard ids.contains(id) else { continue }
                guard !profile.isEmpty, layout.profiles.updateValue(profile, forKey: id) == nil else {
                    throw BridgeFailure.malformed
                }
            }
        }
        // Whether the computer is kept awake (0.26); then what 0.29 tells,
        // read forward, each list with its count first. A part that cannot
        // be read leaves the list as a computer of before tells it.
        if available >= 4 { layout.awake = try u32() == 1 }
        if available > 0, let list = listState(Set(all)) {
            layout.list = list
            if let awake = list.awake { layout.awake = awake }
            try? ending(of: &layout)
        }
        guard layout.ordered.count == all.count else { throw BridgeFailure.malformed }
        return layout
    }

    /// What the list tells after the awake flag (0.29): each Terminal in a
    /// workspace, the rows put away with their marks, the workspaces muted,
    /// the rows looked at lately, how the notifications changed and how
    /// many are unread, and the awake flag again. Nil where it is not whole.
    mutating func listState(_ ids: Set<TerminalID>) -> ListState? {
        let start = offset
        func row(_ r: inout Reader) throws -> MarkedRow {
            switch try r.u32() {
            case 0:
                let id = try r.string()
                guard id.utf8.count <= 256 else { throw BridgeFailure.malformed }
                return .workspace(id)
            case 1: return .terminal(try r.u32())
            default: throw BridgeFailure.malformed
            }
        }
        do {
            var state = ListState()
            for _ in 0..<(try count(stride: 8)) {
                let id = try u32()
                let workspace = try string()
                if ids.contains(id) { state.workspaces[id] = workspace }
            }
            for _ in 0..<(try count(stride: 25)) {
                let at = try row(&self)
                let put = try u32()
                let until = try u64()
                let when = try u64()
                let why = try u32()
                guard let mark = RowMark(put: put, until: until, at: when, why: why) else { throw BridgeFailure.malformed }
                state.marks[at] = mark
            }
            for _ in 0..<(try count(stride: 4)) { state.muted.insert(try string()) }
            for _ in 0..<(try count(stride: 16)) {
                let at = try row(&self)
                state.touched[at] = try u64()
            }
            state.revision = try u64()
            state.unread = try u32()
            // Each Terminal whose conversation waits for its plan, its count
            // first: a computer of before tells only the awake flag after the
            // unread count. A part that does not read is passed by, and the
            // flag is read where it ends the answer.
            if available >= 8 {
                let at = offset
                if let plans = try? plans(ids) {
                    state.plans = plans
                } else {
                    offset = max(at, data.count - 4)
                }
            }
            if available >= 4 { state.awake = try u32() == 1 }
            return state
        } catch {
            offset = start
            return nil
        }
    }

    /// What stands at the list's very end, each part there only where it or
    /// one behind it has something to tell, and closed by the awake flag: the
    /// Helpers a chat shows, the agents asleep, the updates (0.42.2), and when
    /// a person last wrote in what the list has (0.50). The first two the phone
    /// knows by other ways. A part that does not read whole is not told, and
    /// what is behind it cannot be found then.
    mutating func ending(of layout: inout Sidebar) throws {
        guard available >= 4 else { return }
        for _ in 0..<(try count(stride: 8)) {
            _ = try u32()
            _ = try string()
        }
        _ = try u32()
        guard available >= 4 else { return }
        for _ in 0..<(try count(stride: 12)) {
            _ = try u32()
            _ = try u64()
        }
        _ = try u32()
        guard available >= 4 else { return }
        layout.updates = UpdateEntry.book(reading: try string())
        _ = try u32()
        guard available >= 4 else { return }
        layout.list?.wrote = try wroteTimes()
    }

    /// Each thing a person writes in, by what it is and its name there. A kind
    /// that a later version tells is read past.
    private mutating func wroteTimes() throws -> WroteTimes {
        var times = WroteTimes()
        for _ in 0..<(try count(stride: 24)) {
            let kind = try u32()
            let key = try string()
            let at = Wrote(wrote: try u64(), looked: try u64())
            switch kind {
            case 0: times.rows[.workspace(key)] = at
            case 1: if let id = TerminalID(key) { times.rows[.terminal(id)] = at }
            case 2: times.projects[key] = at
            default: break
            }
        }
        return times
    }

    /// The plans' stops of the Sidebar answer (0.29): each with its
    /// Terminal, its case, its time (0 for none) and its limit's name. One of
    /// a case this app does not know is read past.
    mutating func plans(_ ids: Set<TerminalID>) throws -> [TerminalID: PlanStop] {
        var plans = [TerminalID: PlanStop]()
        for _ in 0..<(try count(limit: 4096, stride: 20)) {
            let id = try u32()
            let word = try string()
            let until = try u64()
            let limit = try string()
            guard word.utf8.count <= 64, limit.utf8.count <= 256 else { throw BridgeFailure.malformed }
            if ids.contains(id), let known = PlanStop.Case(rawValue: word) {
                plans[id] = PlanStop(case: known, until: until, limit: limit)
            }
        }
        return plans
    }

    mutating func turn() throws -> Turn {
        let id = try string()
        let terminal = try u32()
        let number = try u32()
        let depth = try u32()
        let flags = try u32()
        let parent = try u32()
        let agent = try string()
        let model = try string()
        let task = try flag()
        let question = try string()
        let key = try string()
        let folder = try string()
        guard let state = Turn.State(rawValue: try u32()) else { throw BridgeFailure.malformed }
        return try Turn(
            id: id, terminal: terminal, number: number, depth: depth,
            isUser: flags & 1 != 0, unread: flags & 2 != 0, ran: flags & 4 != 0,
            shortened: flags & 8 != 0, parent: parent, agent: agent,
            model: model, task: task, question: question, key: key, folder: folder, state: state, answer: string())
    }
}

extension Request {
    /// The Projects requests a window gives 75 seconds over a Bridge
    /// (`projects/mod.rs`): GitHub answers them, another computer reads its
    /// agents' files first, or an agent's program comes to its end.
    public var waitsForGitHub: Bool {
        guard case .projects(let call) = self, let verb = call.args.first else { return false }
        return Self.longVerbs.contains(verb)
    }

    /// The steps the Core lets run for minutes (`projects/mod.rs`): Git's own,
    /// which may run the repository's hooks, a folder made or taken away, and
    /// agents put to sleep, whose conversations are kept first.
    public var waitsForGit: Bool {
        guard case .projects(let call) = self, let verb = call.args.first else { return false }
        return Self.gitVerbs.contains(verb)
    }

    static let gitVerbs: Set<String> = [
        "commit", "push", "pull", "update", "continue", "abort", "amend", "switch", "discard", "restore", "resolve",
        "fetch", "branches", "refused", "create", "join", "delete", "sleep",
    ]

    static let longVerbs: Set<String> = [
        "pull-page", "pull-more", "pull-diff", "pull-log", "pull-ask", "pull-do", "pull-watch", "pull-shown", "pulls",
        "write-stop", "replace", "replace-undo", "ship", "pr", "pr-choices", "bases", "commits", "upload-part",
        "conversations", "resume", "find", "tasks", "begin", "coming-stop", "turn", "turn-undo", "locate", "relocate",
        "publish", "carry-look", "carry", "abreast",
    ]
}
