import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// A computer with one workspace, "draw-less", that answers what the app asks
/// of its Projects and its list from a script and keeps what it was asked, in
/// order. What is typed into its Terminal it keeps too, and says that it has
/// it only when it is told to.
@MainActor final class ScriptedComputer {
    let host: Computer
    let terminal: Terminal
    private(set) var asked = [[String]]()
    /// What its agents said to each other (`moonship ask`), the newest last.
    var said = [Said]()
    /// The messages by which the whole of a conversation was asked for.
    private(set) var read = [String]()
    /// Answers by their first word, as JSON. One that is not JSON refuses
    /// with those words; nil holds the answer until `release`. "models" is
    /// asked with an agent's name, and answered with its lines.
    var answers: [String: ([String]) -> String?]
    /// What a chat says as it is opened, a line each, by its Terminal.
    var chats = [TerminalID: [String]]()
    /// What the app wrote to each.
    private(set) var written = [TerminalID: String]()
    /// What a chat says to a line the app wrote to it, by its Terminal.
    var talk: ((TerminalID, [String: Any]) -> [String])?
    /// The files of the workspace, as "@" in a chat asks for them; nil: they
    /// can't be listed. And how often they were asked for.
    var files: [String]?
    private(set) var listings = 0
    /// They are on their way, until `tellFiles()`.
    var holdsFiles = false
    /// Which folder those are of, and whether Git keeps it.
    var root = (folder: "/shop", git: true)
    /// What stands in a file of the workspace, by its path; one that is not
    /// here has no text.
    var texts = [String: String]()
    /// A repository of several, which is asked for by its id: its files with
    /// what stands in each, and which of them are changed.
    struct Kept {
        let folder, branch: String
        var texts = [String: String]()
        var changed = [String]()
    }
    var kept = [String: Kept]()
    /// The files Git has in conflict; nil: its changes can't be read.
    var conflicts: [String]?
    /// What runs in a Terminal; a shell at its prompt where nothing is named.
    var programs = [TerminalID: String]()
    /// The Terminals it was asked to close, each with those named beside it.
    private(set) var closed = [[TerminalID]]()
    /// The programs it was asked to open, each by its words. A new Terminal
    /// is made for it, numbered from 100.
    private(set) var opened = [[String]]()
    /// The workspace each of them was asked for by its row; nil: by a folder
    /// alone.
    private(set) var openedIn = [String?]()
    /// It says nothing as a Terminal is to be closed.
    var keepsStill = false
    /// The Terminals it was asked to pin, each with 1, or with 0 to let go.
    private(set) var pinned = [[UInt32]]()
    /// The tabs it was asked to move, each by its Terminal and the place it is
    /// to have, and why it moves none: nil, it does.
    private(set) var moved = [[UInt32]]()
    var movesNone: String?
    /// What it says of versions and updates, asked in words: `profiles`,
    /// `moonship`, `version NAME`, `updates WORD…`; nil: that is over already.
    /// Without it, it knows nothing of them.
    var upkeep: (([String]) -> String?)?
    /// Its answer to what it is asked of its MCP servers, or why it refuses that.
    var servers: (([String]) -> Result<String, Refused>)?
    struct Refused: Error { let why: String }
    /// Its answer to what it is asked of who hears there, with a recording where one is to be heard; without
    /// it, it is older than that.
    var hearing: (([String], Data) -> Result<String, Refused>)?
    /// What its own models were asked to listen to, and the sound that came for the last one, an empty piece
    /// where the last words are wanted.
    private(set) var listening = [[String]](), sound = [Data]()
    private var hearer: UInt32?
    /// What was asked so and got no answer yet waits for `hearing` to be there.
    var holdsHearing = false
    /// A line not whole yet, by its stream.
    private var begun = [UInt32: String]()
    /// The streams the app has opened to each chat, the last one last.
    private var open = [TerminalID: [UInt32]]()
    private var held = [(id: UInt32, words: [String])]()
    /// What was typed into the Terminal, one for each write.
    private(set) var typed = [String]()
    private var unconfirmed = [UInt32]()
    private var pipe = Pipe()
    private var running: Task<Void, Never>?

    static let id = String(repeating: "a", count: 32)
    static let key = String(repeating: "b", count: 64)

    /// `host`: the computer of a window, else one of its own, of `profile`.
    init(
        _ answers: [String: ([String]) -> String?],
        profile: Profile = Profile(name: "Office", endpoint: .init(host: "host.invalid", user: "test")),
        host: Computer? = nil, greets: Bool = true, terminal make: (Computer) -> Terminal = { Terminal(id: 1, host: $0) }
    ) async throws {
        self.answers = answers
        let host = host ?? Computer(profile)
        self.host = host
        terminal = make(host)
        host.terminals[1] = terminal
        host.layout.rows = host.terminals.keys.sorted().map { .terminal($0) }
        try await connect(greets: greets)
        guard greets else { return }
        host.projects.refresh(on: host)
        // In a project, or in none.
        try await until {
            self.host.projects.row(for: 1)?.workspace != nil || self.host.projects.loose(1) != nil
        }
    }

    /// A connection, or the next one after it broke. `greets`: false, it says nothing at all before `greet()`.
    func connect(greets: Bool = true) async throws {
        running?.cancel()
        let pipe = Pipe()
        if greets { pipe.greet() }
        self.pipe = pipe
        let bridge = Bridge(pipe)
        host.bridge = bridge
        host.state = .online
        (unconfirmed, begun, open) = ([], [:], [:])
        pipe.receive = { [weak self] id, words in self?.answer(id, words) }
        pipe.typed = { [weak self] id, text in
            self?.typed.append(text)
            self?.unconfirmed.append(id)
        }
        pipe.opened = { [weak self] id, terminal in
            self?.open[terminal, default: []].append(id)
            for line in self?.chats[terminal] ?? [] { pipe.say(line, on: id) }
        }
        pipe.wrote = { [weak self] id, terminal, words in self?.wrote(words, to: terminal, on: id) }
        pipe.tell = { [weak self] receipt in self?.told(receipt) ?? [] }
        pipe.list = { [weak self] in
            self?.listings += 1
            return self?.files
        }
        pipe.holds = { [weak self] in self?.holdsFiles == true }
        pipe.root = { [weak self] in self?.root ?? ("/shop", true) }
        pipe.kept = { [weak self] id in self?.kept[id] }
        pipe.text = { [weak self] path in self?.texts[path] }
        pipe.unmerged = { [weak self] in self?.conflicts }
        pipe.runs = { [weak self] terminal in self?.programs[terminal] }
        pipe.closes = { [weak self] terminals in
            self?.closed.append(terminals)
            return self?.keepsStill == false
        }
        pipe.pins = { [weak self] id, on in self?.pinned.append([id, on]) }
        pipe.upkeep = { [weak self] words in self?.upkeep.map { (true, $0(words)) } ?? (false, nil) }
        pipe.servers = { [weak self] words in self?.servers?(words) }
        pipe.hearing = { [weak self] words, recording in
            self?.holdsHearing == true ? nil : self?.hearing?(words, recording) ?? .failure(Refused(why: "malformed request"))
        }
        pipe.listens = { [weak self] id, words in
            self?.listening.append(words)
            self?.hearer = id
            self?.sound = []
        }
        pipe.sounds = { [weak self] id, piece in if id == self?.hearer { self?.sound.append(piece) } }
        pipe.moves = { [weak self] id, place in
            self?.moved.append([id, place])
            return self?.movesNone
        }
        pipe.opens = { [weak self] words, workspace in
            guard let self else { return 0 }
            opened.append(words)
            openedIn.append(workspace)
            let id = TerminalID(99 + opened.count)
            host.terminals[id] = Terminal(id: id, host: host)
            host.layout.rows.append(.terminal(id))
            return id
        }
        running = Task { try? await bridge.run(pipe, device: nil, keeper: nil) { _ in } }
        if greets { try await until { bridge.greeting != nil } }
    }

    /// It says who it is, late.
    func greet() async throws {
        pipe.greet()
        try await until { self.host.bridge?.greeting != nil }
    }

    /// The Terminal in front, with its program ready for keys.
    func show() throws {
        host.selected = 1
        terminal.ingest(.attached(80, 24, 0))
        try #require(terminal.inputReady)
    }

    /// Says that it has what was typed first of what it said nothing of yet.
    func confirm() async throws {
        let bridge = try #require(host.bridge)
        let waiting = bridge.unacknowledgedWrites
        try #require(!unconfirmed.isEmpty)
        pipe.done(unconfirmed.removeFirst())
        try await until { bridge.unacknowledgedWrites < waiting }
    }

    func stop() {
        running?.cancel()
        pipe.close()
    }

    /// Waits for what the app does by itself.
    func until(_ done: () -> Bool, _ place: SourceLocation = #_sourceLocation) async throws {
        if try await !comes(done) { try #require(done(), sourceLocation: place) }
    }

    /// The files that were asked for meanwhile are here now.
    func tellFiles() {
        holdsFiles = false
        pipe.release()
    }

    /// The chat of a Terminal says a line by itself.
    func say(_ line: String, in terminal: TerminalID) {
        if let id = open[terminal]?.last { pipe.say(line, on: id) }
    }

    /// The model that listens says a line.
    func hears(_ line: String) { if let hearer { pipe.reply(hearer, line, told: true) } }

    private func wrote(_ words: String, to terminal: TerminalID, on id: UInt32) {
        written[terminal, default: ""] += words
        var lines = words.components(separatedBy: "\n")
        let rest = lines.removeLast()
        defer { begun[id, default: ""] += rest }
        for line in lines {
            let whole = (begun.removeValue(forKey: id) ?? "") + line
            guard let asked = try? JSONSerialization.jsonObject(with: Data(whole.utf8)) as? [String: Any] else {
                continue
            }
            for answer in talk?(terminal, asked) ?? [] { pipe.say(answer, on: id) }
        }
    }

    /// Those asked with this first word.
    func asked(_ word: String) -> [[String]] { asked.filter { $0.first == word } }

    /// Sends the answers held back, as the script has them now.
    func release() {
        let waiting = held
        held = []
        for one in waiting { answer(one.id, one.words, again: true) }
    }

    private func answer(_ id: UInt32, _ words: [String], again: Bool = false) {
        if !again { asked.append(words) }
        let said: String?
        if words.first == "list", answers["list"] == nil {
            said = """
                {"version":1,"workspaces":[{"id":"\(Self.id)","root":"/shop","project":"shop","name":"draw-less","folder":"/shop/draw-less",\
                "branch":"topic","terminals":[1],"git":true,"deletable":true}],"agents":[]}
                """
        } else if let script = answers[words.first ?? ""] {
            said = script(words)
        } else {
            said = "Unknown Projects command."
        }
        guard let said else {
            held.append((id, words))
            return
        }
        // A list, a name to a line, is an answer too.
        pipe.reply(id, said, told: words.first == "models" || said.hasSuffix("\n"))
    }

    /// A question of one agent to another in a Terminal, and its answer.
    struct Said {
        var id: String
        var terminal: TerminalID
        var question = "", answer = ""
        var state = Turn.State.answered
        var byPerson = false
    }

    /// The newest of each conversation, the newest first, as the Core tells
    /// its overview; or the whole of the one a message is of.
    private func told(_ receipt: String?) -> [Said] {
        guard let receipt else {
            var seen = Set<TerminalID>()
            return said.reversed().filter { seen.insert($0.terminal).inserted }
        }
        read.append(receipt)
        guard let terminal = said.first(where: { $0.id == receipt })?.terminal else { return [] }
        return said.filter { $0.terminal == terminal }
    }

    /// The bytes between the app and the computer, one channel for each question.
    private final class Pipe: BridgePipe, @unchecked Sendable {
        let output: AsyncThrowingStream<SSHOutput, Error>
        private let source: AsyncThrowingStream<SSHOutput, Error>.Continuation
        /// What was asked, once it is whole. The app writes on the main actor.
        var receive: (@MainActor (UInt32, [String]) -> Void)?
        /// A chat was opened, on a channel of its own.
        var opened: (@MainActor (UInt32, TerminalID) -> Void)?
        var wrote: (@MainActor (UInt32, TerminalID, String) -> Void)?
        private var chats = [UInt32: TerminalID]()
        var typed: (@MainActor (UInt32, String) -> Void)?
        var tell: (@MainActor (String?) -> [Said])?
        var list: (@MainActor () -> [String]?)?
        /// Whether their list is still on its way, and who asked for it then.
        var holds: (@MainActor () -> Bool)?
        private var held = [(id: UInt32, question: Data)]()
        var root: (@MainActor () -> (folder: String, git: Bool))?
        var kept: (@MainActor (String) -> Kept?)?
        var text: (@MainActor (String) -> String?)?
        var unmerged: (@MainActor () -> [String]?)?
        var runs: (@MainActor (TerminalID) -> String?)?
        var opens: (@MainActor ([String], String?) -> TerminalID)?
        /// Why it is not done.
        var moves: (@MainActor (TerminalID, UInt32) -> String?)?
        /// Whether it is answered.
        var closes: (@MainActor ([TerminalID]) -> Bool)?
        var pins: (@MainActor (TerminalID, UInt32) -> Void)?
        /// Whether it knows of versions and updates, and what it says.
        var upkeep: (@MainActor ([String]) -> (knows: Bool, said: String?))?
        var servers: (@MainActor ([String]) -> Result<String, Refused>?)?
        var hearing: (@MainActor ([String], Data) -> Result<String, Refused>?)?
        var listens: (@MainActor (UInt32, [String]) -> Void)?
        var sounds: (@MainActor (UInt32, Data) -> Void)?
        private var bytes = Data()
        private var questions = [UInt32: Data]()

        init() { (output, source) = AsyncThrowingStream<SSHOutput, Error>.makeStream() }

        func greet() { source.yield(.bytes(Data("MOONBR01".utf8) + Data(0..<28))) }
        func close() { source.finish() }

        func write(_ data: Data) {
            bytes.append(data)
            while bytes.count >= 9 {
                let kind = bytes[bytes.startIndex]
                let id = number(bytes.dropFirst())
                let size = Int(number(bytes.dropFirst(5)))
                guard bytes.count >= 9 + size else { return }
                let body = Data(bytes.dropFirst(9).prefix(size))
                bytes = Data(bytes.dropFirst(9 + size))
                if kind == 2 { take(body, of: id) }
                // It is there: one that leaves this without an answer for two seconds is lost.
                if kind == 5 { source.yield(.bytes(Data([6]) + little(Int(id)) + little(0))) }
            }
        }

        private func take(_ body: Data, of id: UInt32) {
            if let chat = chats[id] {
                // Read, it leaves room for as much more.
                source.yield(.bytes(Data([4]) + little(Int(id)) + little(4) + little(body.count)))
                return MainActor.assumeIsolated { wrote?(id, chat, String(decoding: body, as: UTF8.self)) }
            }
            let all = questions[id, default: Data()] + body
            questions[id] = all
            guard all.count >= 4, all.count == 4 + Int(number(all)) else { return }
            questions[id] = nil
            // 59 opens a chat, by its Terminal.
            if all.count >= 9, all[4] == 59 {
                let chat = number(all.dropFirst(5))
                chats[id] = chat
                return MainActor.assumeIsolated { opened?(id, chat) }
            }
            // 41 asks for an agent's models.
            if all.count >= 9, all[4] == 41 {
                let agent = String(decoding: all.dropFirst(9), as: UTF8.self)
                return MainActor.assumeIsolated { receive?(id, ["models", agent]) }
            }
            // 4 is typed into a Terminal: its number, then the bytes with their length.
            if all.count > 13, all[4] == 4 {
                let text = String(decoding: all.dropFirst(13), as: UTF8.self)
                return MainActor.assumeIsolated { typed?(id, text) }
            }
            // 1 opens a program: how many words, each with its length, and the folder. 58 names its
            // workspace before them.
            if all.count > 9, all[4] == 1 || all[4] == 58 {
                var rest = all.dropFirst(5)
                var workspace: String?
                if all[4] == 58 {
                    let length = Int(number(rest))
                    workspace = String(decoding: rest.dropFirst(4).prefix(length), as: UTF8.self)
                    rest = rest.dropFirst(4 + length)
                }
                let words = words(after: rest.dropFirst(4), Int(number(rest)))
                return send(id, Data([1]) + little(Int(MainActor.assumeIsolated { opens?(words, workspace) ?? 0 })))
            }
            // 15 moves the tab of a Terminal to a place among the others.
            if all.count == 13, all[4] == 15 {
                let why = MainActor.assumeIsolated { moves?(number(all.dropFirst(5)), number(all.dropFirst(9))) }
                return why.map { reply(id, $0) } ?? done(id)
            }
            // 16 pins a Terminal, or lets it go.
            if all.count == 13, all[4] == 16 {
                MainActor.assumeIsolated { pins?(number(all.dropFirst(5)), number(all.dropFirst(9))) }
                return done(id)
            }
            // 22 asks what runs in a Terminal.
            if all.count == 9, all[4] == 22 {
                let program = MainActor.assumeIsolated { runs?(number(all.dropFirst(5))) }
                return send(id, Data([15]) + words(program ?? "zsh") + little(program == nil ? 0 : 1))
            }
            // 35 closes a Terminal, and those named after it.
            if all.count >= 9, all[4] == 35 {
                let terminals = stride(from: 5, to: all.count, by: 4).map { number(all.dropFirst($0)) }
                if MainActor.assumeIsolated({ closes?(terminals) }) != false { done(id) }
                return
            }
            // 45 and 47 of Terminal 0 are of a repository, by the 16 bytes
            // of its id with their length.
            if all.count >= 29, all[4] == 45 || all[4] == 47, number(all.dropFirst(5)) == 0,
                number(all.dropFirst(9)) == 16
            {
                return tell(of: all, to: id)
            }
            // 45 asks for what Git lists as changed.
            if all.count >= 9, all[4] == 45, let files = MainActor.assumeIsolated({ unmerged?() }) {
                var payload = Data([1]) + words("/shop") + words("topic") + little(files.count)
                for path in files { payload += words(path) + words("") + little(0) + little(Int(UInt8(ascii: "U"))) }
                return send(id, payload)
            }
            // 47 with a file's name asks for what stands in it. Behind the
            // folder's 32 bytes and the key's are its length and the name.
            if all.count > 89, all[4] == 47, number(all.dropFirst(45)) == 1 {
                let path = String(decoding: all.dropFirst(89), as: UTF8.self)
                guard let text = MainActor.assumeIsolated({ text?(path) }) else {
                    return send(id, Data([0]) + little(Int(ProjectFileIssue.unsupported.rawValue)))
                }
                return send(id, Data([2]) + words(path) + little(32) + Data(count: 32) + little(1) + words(text))
            }
            if all.count >= 9, all[4] == 47, MainActor.assumeIsolated({ holds?() }) == true {
                return held.append((id, all))
            }
            // 47 alone asks for the files of a folder, told in the order of their bytes.
            if all.count >= 9, all[4] == 47, let files = MainActor.assumeIsolated({ list?() }) {
                let (folder, git) = MainActor.assumeIsolated { root?() } ?? ("/shop", true)
                return list(files, of: folder, git: git, key: Data(count: 32), to: id)
            }
            // 40 is of what agents say: 14 asks for its overview, 2 for the
            // whole of the conversation a message is of.
            if all.count >= 9, all[4] == 40, [2, 14].contains(number(all.dropFirst(5))) {
                let of = all.dropFirst(9)
                let receipt =
                    of.count > 4 ? String(decoding: of.dropFirst(4).prefix(Int(number(of))), as: UTF8.self) : nil
                return reply(id, MainActor.assumeIsolated { tell?(receipt) ?? [] })
            }
            // 62 with words after "mcp" is of its MCP servers.
            let given = all.count > 9 && all[4] == 62 ? Int(number(all.dropFirst(5))) : 0
            let asked = words(after: all.dropFirst(9), given)
            if asked.first == "mcp", let told = MainActor.assumeIsolated({ servers?(Array(asked.dropFirst())) }) {
                switch told {
                case .success(let text): return reply(id, text, told: true)
                case .failure(let refused): return reply(id, refused.why)
                }
            }
            // 75 asks something of who hears there, with a recording behind its words, and 140 the same of
            // its own models, or has one listen; 141 is the sound for that.
            if all.count >= 9, [75, 140, 141].contains(all[4]) {
                if all[4] == 141 { return MainActor.assumeIsolated { sounds?(id, Data(all.dropFirst(9))) } }
                let count = Int(number(all.dropFirst(5)))
                let asked = words(after: all.dropFirst(9), count)
                if all[4] == 140, asked.first == "listen" { return MainActor.assumeIsolated { listens?(id, asked) } }
                let before = asked.reduce(9) { $0 + 4 + $1.utf8.count }
                let recording = all[4] == 75 ? Data(all.dropFirst(before + 4)) : Data()
                switch MainActor.assumeIsolated({ hearing?(asked, recording) }) {
                case .success(let text)?: return reply(id, text, told: true)
                case .failure(let refused)?: return reply(id, refused.why)
                case nil: return
                }
            }
            // Of versions and updates 62 asks for its profiles, 65 for the version of one, 69 which Moonship
            // it runs, 131 something of its updates, and 132 how Moonship is set up in its agents.
            if let first = [62: "profiles", 65: "version", 69: "moonship", 131: "updates", 132: "setup"][all[4]] {
                let rest = all.dropFirst(5)
                let listed = all[4] == 131 || all[4] == 132
                let more = listed ? Int(number(rest)) : all[4] == 65 ? 1 : 0
                let words = [first] + words(after: listed ? rest.dropFirst(4) : rest, more)
                if let told = MainActor.assumeIsolated({ upkeep?(words) }), told.knows {
                    return reply(id, told.said ?? "It is over already.", told: told.said != nil)
                }
            }
            // 56 is a Projects question, and 130 one of the list's marks and the bell: its words, each with
            // its length.
            guard all.count >= 9, all[4] == 56 || all[4] == 130 else { return reply(id, "malformed request") }
            let words = words(after: all.dropFirst(9), Int(number(all.dropFirst(5))))
            MainActor.assumeIsolated { receive?(id, words) }
        }

        /// Answers what was asked while they were on their way.
        func release() {
            let all = held
            held = []
            for one in all { take(one.question, of: one.id) }
        }

        private func list(_ files: [String], of folder: String, git: Bool, key: Data, to id: UInt32) {
            var payload = Data([1]) + words(folder) + little(32) + key + little(git ? 1 : 0) + little(files.count)
            for path in files.sorted(by: { $0.utf8.lexicographicallyPrecedes($1.utf8) }) { payload += words(path) }
            send(id, payload)
        }

        /// What a repository of several is asked for by its id: its changes,
        /// its files, or what stands in one of them.
        private func tell(of all: Data, to id: UInt32) {
            let name = Data(all.dropFirst(13).prefix(16))
            let hex = name.map { String(format: "%02x", $0) }.joined()
            guard let one = MainActor.assumeIsolated({ kept?(hex) }) else {
                return all[4] == 45
                    ? send(id, Data([0]) + words("Its folder is not there."))
                    : send(id, Data([0]) + little(Int(ProjectFileIssue.changed.rawValue)))
            }
            if all[4] == 45 {
                var payload = Data([1]) + words(one.folder) + words(one.branch) + little(one.changed.count)
                for path in one.changed {
                    payload += words(path) + words("") + little(0) + little(Int(UInt8(ascii: "M")))
                }
                return send(id, payload)
            }
            guard number(all.dropFirst(29)) == 1 else {
                return list(Array(one.texts.keys), of: one.folder, git: true, key: name + name, to: id)
            }
            // The key with its length, then the path with its own.
            let path = String(decoding: all.dropFirst(73), as: UTF8.self)
            guard let text = one.texts[path] else {
                return send(id, Data([0]) + little(Int(ProjectFileIssue.unsupported.rawValue)))
            }
            send(id, Data([2]) + words(path) + little(32) + name + name + little(1) + words(text))
        }

        /// `count` words, each behind its length.
        private func words(after bytes: Data, _ count: Int) -> [String] {
            var rest = bytes
            return (0..<count).map { _ in
                let size = Int(number(rest))
                defer { rest = rest.dropFirst(4 + size) }
                return String(decoding: rest.dropFirst(4).prefix(size), as: UTF8.self)
            }
        }

        func say(_ line: String, on id: UInt32) {
            // A long line goes in parts, as a computer's program sends it.
            var rest = Data((line + "\n").utf8)[...]
            while !rest.isEmpty {
                let body = Data(rest.prefix(32 << 10))
                rest = rest.dropFirst(body.count)
                source.yield(.bytes(Data([2]) + little(Int(id)) + little(body.count) + body))
            }
        }

        func reply(_ id: UInt32, _ said: String, told: Bool = false) {
            send(id, Data([told || said.hasPrefix("{") ? 18 : 4]) + words(said))
        }

        private func reply(_ id: UInt32, _ said: [Said]) {
            var payload = Data([22]) + little(said.count)
            for one in said {
                payload += words(one.id) + little(Int(one.terminal)) + little(1) + little(0)
                payload += little(one.byPerson ? 1 : 0) + little(1) + words("claude") + words("") + little(0)
                payload += words(one.question) + words("") + words("/shop")
                payload += little(Int(one.state.rawValue)) + words(one.answer)
            }
            send(id, payload)
        }

        private func send(_ id: UInt32, _ payload: Data) {
            let frame = little(payload.count) + payload
            source.yield(.bytes(Data([2]) + little(Int(id)) + little(frame.count) + frame))
        }

        func done(_ id: UInt32) { source.yield(.bytes(Data([2]) + little(Int(id)) + little(5) + little(1) + [3])) }

        private func words(_ text: String) -> Data { little(text.utf8.count) + Data(text.utf8) }

        private func little(_ value: Int) -> Data { withUnsafeBytes(of: UInt32(value).littleEndian) { Data($0) } }
        private func number(_ data: Data) -> UInt32 {
            data.prefix(4).enumerated().reduce(0) { $0 | UInt32($1.element) << (8 * UInt32($1.offset)) }
        }
    }
}

/// Looks until it is so, for as long as the app may need on a busy computer. After each look the app has as long for
/// itself as that look took: to look at all that a page says takes longer than most of what the page has to do.
@MainActor func comes(_ met: () -> Bool) async throws -> Bool {
    let clock = ContinuousClock(), began = clock.now
    for look in 0..<4_000 {
        let before = clock.now
        if met() { return true }
        if look > 200, before - began > .seconds(20) { break }
        try await Task.sleep(for: max(.milliseconds(2), clock.now - before))
    }
    return false
}
