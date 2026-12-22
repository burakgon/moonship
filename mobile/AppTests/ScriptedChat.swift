import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// A chat in Terminal 5 of a scripted computer: it takes what it is asked,
/// but for what a test makes it refuse or leave without an answer.
@MainActor final class ScriptedChat {
    let fleet = Fleet(windows: ProfileWindows())
    let host: Computer
    private(set) var terminal: Terminal
    let chat = UUID().uuidString.replacing("-", with: "").lowercased()
    private(set) var computer: ScriptedComputer
    /// What the chat was asked, in order.
    private(set) var asked = [[String: Any]]()
    /// The words it refuses with, by what is asked of it.
    var refuses = [String: String]()
    /// What it is asked and leaves without an answer.
    var holds = Set<String>()
    /// What more an answer says, by what is asked.
    var answers = [String: String]()
    /// The draft it keeps, as its program tells it: at each hello, and to
    /// all that show it as one of them writes it.
    private(set) var draft: [String: Any]?
    private var reached = true
    var can = ["queue", "steer", "draft", "move", "rewind", "stop"]
    private var clock = 1
    private var window: UIWindow?
    private var before: UIWindow?

    var feed: ChatFeed { terminal.chatFeed() }
    /// The words this phone keeps for the conversation.
    var kept: String { UserDefaults.standard.string(forKey: "chat-draft-" + chat) ?? "" }

    /// `follows`: the conversation goes on in the Terminal's own program.
    init(follows: Bool = false) async throws {
        computer = try await ScriptedComputer([:])
        host = computer.host
        terminal = Terminal(id: 5, host: host)
        host.terminals[5] = terminal
        host.layout.rows = [.terminal(1), .terminal(5)]
        if follows { host.layout.talks[5] = chat } else { host.layout.chats[5] = chat }
        fleet.computers = [host]
        fleet.focused = host.id
        fleet.compactColumn = .detail
        host.select(5)
        open()
    }

    private func open() {
        let can = can.map { "\"\($0)\"" }.joined(separator: ",")
        computer.chats[5] =
            [#"{"hello":1,"chat":"\#(chat)","epoch":"\#(chat)","agent":"claude","name":"Claude Code","folder":"/shop"}"#]
            + (draft.map { [line(["n": 0, "draft": $0])] } ?? [])
            + [#"{"n":0,"state":{"phase":"quiet","can":[\#(can)],"form":"chat"}}"#, #"{"ready":true,"n":0}"#]
        computer.talk = { [weak self] _, line in self?.answer(line) ?? [] }
    }

    private func answer(_ line: [String: Any]) -> [String] {
        guard let key = line["key"] as? String, let what = line["do"] as? String else { return [] }
        asked.append(line)
        if holds.contains(what) { return [] }
        if let why = refuses[what] { return [#"{"re":"\#(key)","error":"\#(why)"}"#] }
        let answer = #"{"re":"\#(key)"\#(answers[what].map { "," + $0 } ?? "")}"#
        guard what == "draft" else { return [answer] }
        return [keep(line, by: UIDevice.current.name), answer]
    }

    /// Its program keeps the draft one of them wrote, and tells all of it.
    private func keep(_ written: [String: Any], by: String) -> String {
        clock += 1
        var next: [String: Any] = ["text": written["text"] ?? "", "at": clock, "by": by]
        for name in ["quotes", "files"] { next[name] = written[name] }
        draft = next
        open()
        return line(["n": 0, "draft": next])
    }

    /// The field is written in at the desk.
    func desk(_ words: String, _ more: [String: Any] = [:]) {
        let told = keep(["text": words].merging(more) { $1 }, by: "MacBook")
        if reached { say(told) }
    }

    /// The program that runs it started anew, and has no draft.
    func forget() {
        draft = nil
        open()
    }

    private func line(_ object: [String: Any]) -> String {
        String(
            decoding: (try? JSONSerialization.data(withJSONObject: object, options: .sortedKeys)) ?? Data(),
            as: UTF8.self)
    }

    /// What it was asked to do of this kind.
    func asked(_ what: String) -> [[String: Any]] { asked.filter { $0["do"] as? String == what } }

    func say(_ line: String) { computer.say(line, in: 5) }
    func until(_ done: () -> Bool, _ place: SourceLocation = #_sourceLocation) async throws {
        try await computer.until(done, place)
    }

    /// The computer is out of reach.
    func lose() {
        reached = false
        computer.stop()
        host.bridge = nil
        host.state = .suspended
        feed.attach(nil)
    }

    /// The chat is there, over another connection where one was lost.
    func reach() async throws {
        if !reached { computer = try await ScriptedComputer([:], host: host) }
        reached = true
        open()
        feed.attach(host.bridge)
        try await until { self.feed.session.ready }
    }

    /// The app closed and was started again: only what is kept on the phone
    /// is there.
    func startAnew() {
        lose()
        feed.detach()
        ChatWriting.read[chat] = nil
        terminal = Terminal(id: 5, host: host)
        host.terminals[5] = terminal
    }

    /// The chat comes into sight, as its tab is chosen.
    func appear() async throws {
        host.select(5)
        let scene = try await scene()
        if window == nil {
            before = scene.keyWindow
            window = UIWindow(windowScene: scene)
        }
        shown.terminal = terminal
        if window?.rootViewController == nil {
            window?.rootViewController = UIHostingController(
                rootView: Pane(host: host, shown: shown)
                    .environment(fleet).environment(Preferences.shared).environment(\.theme, .dark))
        }
        window?.makeKeyAndVisible()
        try await until { self.field != nil && self.feed.ready }
        try await Task.sleep(for: .milliseconds(100))
    }

    /// Another tab is in front: the chat's view goes, as a pane lets it go.
    func leave() async throws {
        host.select(1)
        shown.terminal = nil
        try await until { self.field == nil }
        try await Task.sleep(for: .milliseconds(100))
    }

    /// The tab a pane shows.
    @MainActor @Observable final class Shown { var terminal: Terminal? }
    private let shown = Shown()

    private struct Pane: View {
        let host: Computer
        let shown: Shown

        var body: some View {
            if let terminal = shown.terminal {
                ChatView(host: host, terminal: terminal, feed: terminal.chatFeed(), alone: true)
                    .id(ObjectIdentifier(terminal))
            } else {
                Color.clear
            }
        }
    }

    /// The field on the screen.
    var field: UITextView? {
        func find(in view: UIView?) -> UITextView? {
            if let found = view as? UITextView { return found }
            return view?.subviews.lazy.compactMap(find).first
        }
        return find(in: window)
    }

    private func scene() async throws -> UIWindowScene {
        for _ in 0..<200 {
            if let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first {
                return scene
            }
            try await Task.sleep(for: .milliseconds(50))
        }
        return try #require(nil, "No window scene after ten seconds.")
    }

    func end() {
        window?.isHidden = true
        window?.rootViewController = nil
        before?.makeKeyAndVisible()
        feed.detach()
        computer.stop()
        fleet.shutdown()
        for name in ["chat-draft-", "chat-untold-", "chat-outbox-", "questions-"] {
            UserDefaults.standard.removeObject(forKey: name + chat)
        }
    }
}
