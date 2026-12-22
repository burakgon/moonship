import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// A computer with one workspace, "draw-less", that answers what the app asks
/// of its Projects from a script and keeps what it was asked, in order.
@MainActor final class ScriptedComputer {
    let host: Computer
    let terminal: Terminal
    private(set) var asked = [[String]]()
    /// Answers by their first word, as JSON. One that is not JSON refuses
    /// with those words; nil holds the answer until `release`. "models" is
    /// asked with an agent's name, and answered with its lines.
    var answers: [String: ([String]) -> String?]
    /// What a chat says as it is opened, a line each, by its Terminal.
    var chats = [TerminalID: [String]]()
    /// What the app wrote to each.
    private(set) var written = [TerminalID: String]()
    private var held = [(id: UInt32, words: [String])]()
    private let pipe: Pipe
    private var running: Task<Void, Never>?

    static let id = String(repeating: "a", count: 32)
    static let key = String(repeating: "b", count: 64)

    /// `host`: the computer of a window, else one of its own.
    init(_ answers: [String: ([String]) -> String?], host: Computer? = nil) async throws {
        self.answers = answers
        let host = host ?? Computer(Profile(name: "Office", endpoint: .init(host: "host.invalid", user: "test")))
        self.host = host
        terminal = Terminal(id: 1, host: host)
        pipe = Pipe()
        let bridge = Bridge(pipe)
        host.bridge = bridge
        host.terminals[1] = terminal
        host.layout.rows = host.terminals.keys.sorted().map { .terminal($0) }
        host.state = .online
        pipe.receive = { [weak self] id, words in self?.answer(id, words) }
        let pipe = pipe
        pipe.opened = { [weak self] id, terminal in
            for line in self?.chats[terminal] ?? [] { pipe.say(line, on: id) }
        }
        pipe.wrote = { [weak self] terminal, words in self?.written[terminal, default: ""] += words }
        running = Task { try? await bridge.run(pipe, device: nil, keeper: nil) { _ in } }
        try await until { bridge.greeting != nil }
        host.projects.refresh(on: host)
        try await until { self.host.projects.row(for: 1)?.workspace != nil }
    }

    func stop() {
        running?.cancel()
        pipe.close()
    }

    /// Waits for what the app does by itself.
    func until(_ done: () -> Bool, _ place: SourceLocation = #_sourceLocation) async throws {
        for _ in 0..<2_000 where !done() { try await Task.sleep(for: .milliseconds(2)) }
        try #require(done(), sourceLocation: place)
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
        pipe.reply(id, said, told: words.first == "models")
    }

    /// The bytes between the app and the computer, one channel for each question.
    private final class Pipe: BridgePipe, @unchecked Sendable {
        let output: AsyncThrowingStream<SSHOutput, Error>
        private let source: AsyncThrowingStream<SSHOutput, Error>.Continuation
        /// What was asked, once it is whole. The app writes on the main actor.
        var receive: (@MainActor (UInt32, [String]) -> Void)?
        /// A chat was opened, on a channel of its own.
        var opened: (@MainActor (UInt32, TerminalID) -> Void)?
        var wrote: (@MainActor (TerminalID, String) -> Void)?
        private var chats = [UInt32: TerminalID]()
        private var bytes = Data()
        private var questions = [UInt32: Data]()

        init() {
            (output, source) = AsyncThrowingStream<SSHOutput, Error>.makeStream()
            source.yield(.bytes(Data("MOONBR01".utf8) + Data(0..<28)))
        }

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
            }
        }

        private func take(_ body: Data, of id: UInt32) {
            if let chat = chats[id] {
                return MainActor.assumeIsolated { wrote?(chat, String(decoding: body, as: UTF8.self)) }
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
            // 56 is a Projects question: its words, each with its length.
            guard all.count >= 9, all[4] == 56 else { return reply(id, "malformed request") }
            var rest = all.dropFirst(9)
            var words = [String]()
            for _ in 0..<number(all.dropFirst(5)) {
                let size = Int(number(rest))
                words.append(String(decoding: rest.dropFirst(4).prefix(size), as: UTF8.self))
                rest = rest.dropFirst(4 + size)
            }
            MainActor.assumeIsolated { receive?(id, words) }
        }

        func say(_ line: String, on id: UInt32) {
            let body = Data((line + "\n").utf8)
            source.yield(.bytes(Data([2]) + little(Int(id)) + little(body.count) + body))
        }

        func reply(_ id: UInt32, _ said: String, told: Bool = false) {
            let words = Data(said.utf8)
            let payload = Data([told || said.hasPrefix("{") ? 18 : 4]) + little(words.count) + words
            let frame = little(payload.count) + payload
            source.yield(.bytes(Data([2]) + little(Int(id)) + little(frame.count) + frame))
        }

        private func little(_ value: Int) -> Data { withUnsafeBytes(of: UInt32(value).littleEndian) { Data($0) } }
        private func number(_ data: Data) -> UInt32 {
            data.prefix(4).enumerated().reduce(0) { $0 | UInt32($1.element) << (8 * UInt32($1.offset)) }
        }
    }
}
