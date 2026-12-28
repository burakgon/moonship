import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// How full a conversation is and its sub-agents, for every agent that tells
/// them, and a choice that cannot be made now.
@MainActor @Suite(.serialized) struct PanelsTests {
    private let codex = (id: "codex", name: "Codex")

    private func chat(
        _ agent: (id: String, name: String), can: [String], follows: Bool = false, told: [String: Any] = [:],
        items: [[String: Any]] = [["id": "i1", "kind": "user", "text": "one", "state": "sent"]]
    ) async throws -> ScriptedChat {
        let talk = try await ScriptedChat(follows: follows, agent: agent)
        talk.can = ["queue", "draft"] + can
        talk.begin(with: items)
        talk.plan(told)
        try await talk.appear()
        try await talk.until { talk.feed.items.count == items.count }
        return talk
    }

    private func words(_ key: String.LocalizationValue) -> String { String(localized: key) }
    /// A part of a conversation's room as the phone's language writes it.
    private func part(_ tokens: String, _ percent: Int) -> String { tokens + " · " + percent.formatted(.percent) }

    // MARK: How full it is

    private let full: [String: Any] = [
        "context": ["used": 48_000, "of": 272_000], "usage": ["input": 31_000, "cached": 12_000, "output": 5_000],
    ]

    /// An agent that tells its total alone: the page is drawn from what the
    /// chat says all the time, asks nothing and makes nothing up.
    @Test func oneThatTellsItsTotalAloneSaysHowFullItIsAndNotWhatFillsIt() async throws {
        let talk = try await chat(codex, can: ["room", "compact"], told: full)
        defer { talk.end() }
        #expect(ChatPanel.offered(talk.feed).contains(.context))
        #expect(ChatSlash.typed("/context", feed: talk.feed)?.0.run == .panel(.context))
        try await talk.show(ChatContextLook(feed: talk.feed))
        try await talk.until { talk.reads(ChatCount.fullness(used: 48_000, of: 272_000)) }
        #expect(talk.reads(part("48K", 18)) && talk.reads(part("224K", 82)) && talk.reads(words("Tokens used")))
        #expect(talk.reads(words("\("Codex") says how full it is, not what fills it.")))
        #expect(!talk.reads(words("Cost, as the agent counts it")) && talk.reads(words("Compact")))
        // It goes with what the chat says next.
        talk.plan(["context": ["used": 136_000, "of": 272_000], "usage": ["cost": 0.42]])
        try await talk.until {
            talk.reads(part("136K", 50)) && talk.reads(words("Cost, as the agent counts it"))
                && !talk.reads(words("Tokens used"))
        }
        #expect(talk.asked("look").isEmpty)
        // After a compaction nothing is told until its next answer.
        talk.plan([:])
        let unsaid = words("\("Codex") has not said how much this conversation holds yet: send a message first.")
        try await talk.until { talk.reads(unsaid) && !talk.reads(part("136K", 50)) && !talk.reads(words("Free")) }
    }

    /// The word stands only while the agent tells its total.
    @Test func contextIsOfferedWhileEitherWordStands() async throws {
        let talk = try await chat((id: "kimi", name: "Kimi"), can: ["room"])
        defer { talk.end() }
        #expect(ChatPanel.offered(talk.feed).contains(.context))
        talk.can = ["queue", "draft"]
        talk.plan([:])
        try await talk.until { !talk.feed.tellsContext }
        #expect(!ChatPanel.offered(talk.feed).contains(.context))
        #expect(ChatSlash.typed("/context", feed: talk.feed) == nil)
        talk.can = ["queue", "draft", "context"]
        talk.plan([:])
        try await talk.until { talk.feed.tellsKinds }
        #expect(ChatPanel.offered(talk.feed).contains(.context))
    }

    /// Claude Code in its Terminal without Moonship's mod: what would have it
    /// tell more is said.
    @Test func aClaudeCodeInItsTerminalSaysWhatItIsWithout() async throws {
        let mod = words("Without Moonship’s mod Claude Code says how full it is here, not what fills it.")
        for follows in [true, false] {
            let talk = try await chat(
                (id: "claude", name: "Claude Code"), can: ["room"], follows: follows,
                told: full.merging(["follows": follows]) { $1 })
            defer { talk.end() }
            try await talk.show(ChatContextLook(feed: talk.feed))
            try await talk.until { talk.reads(part("48K", 18)) }
            #expect(talk.reads(mod) == follows)
            #expect(talk.reads(words("\("Claude Code") says how full it is, not what fills it.")) != follows)
        }
    }

    /// One that tells what fills it is asked, and what was told last stays
    /// where the computer does not answer.
    @Test func whatFillsItIsAskedAndTheLastFiguresStay() async throws {
        let talk = try await chat((id: "claude", name: "Claude Code"), can: ["context"], told: full)
        defer { talk.end() }
        talk.answers["look"] =
            #""used":48000,"of":272000,"kinds":[{"name":"Messages","tokens":40000},{"name":"Free space","tokens":224000}]"#
        try await talk.show(ChatContextLook(feed: talk.feed))
        try await talk.until { talk.reads("Messages") }
        #expect(talk.asked("look").map { $0["at"] as? String } == ["context"] && !talk.reads("Free space"))
        #expect(!talk.reads(words("\("Claude Code") says how full it is, not what fills it.")))
        // The mod may go: then it is the total alone.
        talk.can = ["queue", "draft", "room"]
        talk.plan(full)
        try await talk.until {
            talk.reads(words("\("Claude Code") says how full it is, not what fills it.")) && !talk.reads("Messages")
        }
        // Out of reach the total stays, and it is said that nothing came.
        talk.can = ["queue", "draft", "context"]
        talk.plan(full)
        try await talk.until { talk.reads("Messages") }
        talk.lose()
        try await talk.show(ChatContextLook(feed: talk.feed))
        try await talk.until { talk.reads(words("\("Claude Code") did not answer. Try again.")) }
        #expect(talk.reads(part("48K", 18)))
    }

    // MARK: MCP servers

    private func servers(_ told: String, of agent: String) throws -> ChatServers {
        ChatServers(ChatValue(try JSONSerialization.jsonObject(with: Data("{\(told)}".utf8))), of: agent)
    }

    /// An agent that tells a chat nothing of its servers has them shown all
    /// the same: without a circle and a state, and with where to look.
    @Test func everyAgentHasItsServersAndOneThatTellsNoStateSaysWhereToLook() async throws {
        let talk = try await chat((id: "pi", name: "Pi"), can: ["servers"])
        defer { talk.end() }
        #expect(ChatPanel.offered(talk.feed).contains(.mcp))
        #expect(ChatSlash.typed("/mcp", feed: talk.feed)?.0.run == .panel(.mcp))
        talk.answers["look"] =
            #""servers":[{"name":"github","where":"dynamic","list":true,"tools":[{"name":"get_issue"}]},{"name":"postgres","where":"dynamic","list":true,"from":"message"},{"name":"wiki","where":"user"}],"tells":"/mcp""#
        try await talk.show(ChatPanelLook(feed: talk.feed, panel: .mcp))
        try await talk.until { talk.reads(words("\(3) servers")) }
        #expect(talk.reads(words("Your list")) && talk.reads(words("Yours")) && talk.reads(words("1 tool")))
        #expect(talk.reads(words("From your next message") + " · " + words("Your list")))
        #expect(talk.reads(words("\("Pi") tells its state in its own /mcp, in its Terminal.")))
        #expect(!talk.reads(words("Failed")))
    }

    /// One of the person's list says so beside its state, and what the chat
    /// has not yet of it stands under the agent's own.
    @Test func aServerOfTheListIsToldFromTheAgentsOwn() throws {
        let told = try servers(
            #""servers":[{"name":"github","state":"on","where":"dynamic","list":true},{"name":"jira","state":"on","where":"user"},{"name":"notion","state":"on","where":"dynamic","list":true,"until":"message"},{"name":"moonship","state":"failed","where":"dynamic","why":"It ended at once."}],"soon":[{"name":"docs","where":"dynamic","list":true,"from":"message"},{"name":"slow","where":"dynamic","list":true,"why":"No answer within a minute."}]"#,
            of: "Claude Code")
        let on = words("Connected")
        let list = words("Your list")
        #expect(
            told.all.map(\.line) == [
                on + " · " + list, on + " · " + words("Yours"),
                on + " · " + list + " · " + words("Until your next message"),
                words("Failed") + " · " + words("Given at start"), words("From your next message") + " · " + list, list,
            ])
        #expect(told.all.map { $0.why != nil } == [false, false, false, true, false, true])
        #expect(told.all.allSatisfy { $0.ink != nil } && told.listed)
        // What is wrong with one of the list is mended on a computer; with one
        // of the agent's own it is not.
        #expect(told.notes == [words("Try or change one of your list in MCP Servers, on a computer.")])
        let own = try servers(
            #""servers":[{"name":"jira","state":"failed","where":"user","why":"It ended at once."}],"soon":[]"#,
            of: "Claude Code")
        #expect(own.notes.isEmpty)
        #expect(told.count == words("\(3) of \(4) connected"))
    }

    /// Why one has none, or not all, is said under them; an empty panel says
    /// where one is added, where the computer has a list to add it to.
    @Test func whatAnAgentIsNotGivenIsSaidUnderItsServers() throws {
        let qwen = try servers(#""servers":[],"tells":"","none":"Its arguments turn servers off""#, of: "Qwen Code")
        #expect(
            qwen.notes == [
                words("\("Qwen Code") has none of your list.") + " " + ChatWords.local("Its arguments turn servers off")
                    + "."
            ])
        #expect(qwen.all.isEmpty && qwen.count == nil && qwen.listed)
        let gemini = try servers(
            #""servers":[{"name":"github","where":"dynamic","list":true},{"name":"docs","list":true,"from":"chat"},{"name":"old","list":true,"until":"chat"}],"tells":"","commands":true"#,
            of: "Gemini CLI")
        #expect(
            gemini.notes == [
                words("\("Gemini CLI") takes only servers that are a command."),
                words("\("Gemini CLI") does not tell a chat whether they are connected."),
            ])
        #expect(gemini.count == words("\(3) servers") && gemini.all[0].ink == nil)
        // It takes no conversation up again: what changed is for another one.
        let list = " · " + words("Your list")
        #expect(
            gemini.all.map(\.line) == [
                words("Your list"), words("In a new chat") + list, words("For as long as this chat goes on") + list,
            ])
        // An earlier Moonship there has no list, and says no more than it did.
        let earlier = try servers(#""servers":[{"name":"docs","state":"ready"}]"#, of: "Codex")
        #expect(!earlier.listed && earlier.notes.isEmpty && earlier.all[0].line == words("Starts when it is used"))
    }

    // MARK: Sub-agents at work

    private func helper(_ id: String, _ what: String, _ more: [String: Any] = [:]) -> [String: Any] {
        [
            "id": id, "kind": "step", "verb": "agent", "title": "Asking a sub-agent", "what": what, "state": "doing",
            "background": true, "began": Date.now.timeIntervalSince1970 * 1000 - 5_000,
        ].merging(more) { $1 }
    }

    /// The agent answered and its helpers work on: the field says how many,
    /// and the page has each, with its stop where one can be stopped alone.
    @Test func thoseAtWorkAreSaidWhileTheChatIsQuiet() async throws {
        let talk = try await chat(
            codex, can: ["agents"],
            items: [
                helper("a", "Survey the retry tests", ["stop": true]), helper("b", "Read the callers"),
                helper("c", "Inside the first", ["in": "a"]),
                ["id": "d", "kind": "step", "verb": "tool", "title": "Waiting for sub-agents", "state": "doing"],
            ])
        defer { talk.end() }
        #expect(talk.feed.helpers.map(\.id) == ["a", "b"] && talk.feed.state?.phase == "quiet")
        try await talk.until { talk.shows("chat-by-itself") && talk.reads(words("\(2) sub-agents")) }
        talk.answers["look"] = #""agents":[]"#
        try await talk.show(ChatAgentsPage(host: talk.host, terminal: talk.terminal, feed: talk.feed))
        try await talk.until { talk.reads("Survey the retry tests") && talk.reads(words("Working now")) }
        #expect(talk.takes("chat-stop-step-a") && !talk.shows("chat-stop-step-b"))
        // One that another began stands under that.
        #expect(talk.reads("Inside the first"))
        // Why one was not stopped stands in its row.
        talk.refuses["act"] = "It has ended already, or cannot be stopped alone."
        try await talk.press("chat-stop-step-a")
        try await talk.until { talk.reads(ChatWords.local("It has ended already, or cannot be stopped alone.")) }
        #expect(talk.asked("act").last?["id"] as? String == "a" && talk.feed.problemWithSend == nil)
        // They end: the field and the page say nothing of them any more.
        talk.begin(with: [
            helper("a", "Survey the retry tests", ["state": "done"]),
            helper("b", "Read the callers", ["state": "stopped"]),
        ])
        try await talk.until { talk.feed.helpers.isEmpty && !talk.reads(words("Working now")) }
        try await talk.until { talk.feed.running.isEmpty }
    }

    /// The row over the field says it while the agent works, too, and a press opens those
    /// alone, over half of the chat; both are gone once the last of them ended.
    @Test func theFieldSaysHowManyWorkOnUntilTheLastEnded() async throws {
        let server: [String: Any] = [
            "id": "s", "kind": "step", "verb": "run", "title": "Running", "what": "npm start", "background": true,
            "state": "doing",
        ]
        let talk = try await chat(codex, can: ["agents"], items: [helper("a", "Survey the retry tests"), server])
        defer { talk.end() }
        try await talk.until { talk.label("chat-by-itself") == words("1 sub-agent") + ", " + words("1 command") }
        talk.working = true
        talk.plan([:])
        try await talk.press("chat-by-itself")
        try await talk.until { talk.sheet != nil && talk.reads(words("Working Now")) }
        #expect(talk.shows("chat-running-a") && talk.shows("chat-running-s") && !talk.shows("chat-stop-all"))
        // A command alone goes by its own name.
        talk.begin(with: [helper("a", "Survey the retry tests", ["state": "done"]), server])
        try await talk.until { talk.feed.byItself.name == "npm start" && !talk.shows("chat-running-a") }
        #expect(talk.shows("chat-running-s"))
        talk.begin(with: [
            helper("a", "Survey the retry tests", ["state": "done"]), server.merging(["state": "stopped"]) { $1 },
        ])
        try await talk.until { talk.sheet == nil && talk.shows("chat-field") && !talk.shows("chat-by-itself") }
    }

    /// The list of what the agent does opens in its place over its row, which stays where it
    /// is, and is remembered so.
    @Test func theListOverTheFieldOpensInItsPlace() async throws {
        ChatTodosOpen.shared.on = false
        defer { ChatTodosOpen.shared.on = false }
        let steps = (1...9).map { ["text": "Step \($0)", "state": $0 < 7 ? "done" : $0 == 7 ? "doing" : "next"] }
        let talk = try await chat(
            codex, can: [],
            items: [
                ["id": "t", "kind": "turn", "began": Date.now.timeIntervalSince1970 * 1000 - 5_000],
                ["id": "p", "kind": "plan", "turn": "t", "steps": steps],
            ])
        defer { talk.end() }
        talk.working = true
        talk.plan(["todos": ["item": "p", "done": 6, "of": 9, "at": 6, "text": "Step 7"]])
        try await talk.until { talk.label("chat-todos")?.hasSuffix("Step 7") == true }
        let row = try #require(talk.frame("chat-todos"))
        #expect(!talk.reads("Step 6"))
        try await talk.press("chat-todos")
        try await talk.until { talk.reads("Step 6") }
        try await Task.sleep(for: .milliseconds(400))
        let stands = try #require(talk.frame("chat-todos"))
        #expect(abs(stands.maxY - row.maxY) < 1 && ChatTodosOpen.shared.on)
        try await talk.press("chat-todos")
        try await talk.until { !talk.reads("Step 6") }
    }

    // MARK: Their types

    private let types =
        #""agents":[{"name":"reviewer","about":"Reads a change for faults","kind":"project","path":"/shop/.codex/agents/reviewer.toml","shown":".codex/agents/reviewer.toml","model":"fast","tools":"Read, Grep"},{"name":"away","about":"","kind":"project","path":"/shop/.codex/agents/away.toml","shown":".codex/agents/away.toml","link":"/etc/away.toml"},{"name":"mine","about":"My own","kind":"user","path":"/home/a/.codex/agents/mine.toml","shown":"~/.codex/agents/mine.toml"},{"name":"explore","about":"Looks around","kind":"built-in","path":"","shown":""}],"folder":"/shop/.codex/agents""#

    private func page(_ talk: ScriptedChat) -> ChatAgentsPage {
        ChatAgentsPage(host: talk.host, terminal: talk.terminal, feed: talk.feed)
    }

    @Test func theTypesAreListedByWhereTheyAreAndSaidWhereNoneIs() async throws {
        let talk = try await chat(codex, can: ["agents"])
        defer { talk.end() }
        #expect(ChatPanel.offered(talk.feed).contains(.agents))
        talk.answers["look"] = types
        try await talk.show(page(talk))
        try await talk.until { talk.reads("reviewer") }
        for words in [
            words("This project"), words("Yours"), words("Built in"), "~/.codex/agents/mine.toml",
            "Reads a change for faults",
        ] {
            #expect(talk.reads(words), "\(words)")
        }
        #expect(talk.reads(words("Model: \("fast")") + " · " + words("Tools: \("Read, Grep")")))
        #expect(talk.reads(words("A link to \("/etc/away.toml")")))
        // Only what is a file here opens: no link out of its folder, nothing built in.
        #expect(talk.takes("chat-agent-open-reviewer") && talk.takes("chat-agent-open-mine"))
        #expect(!talk.shows("chat-agent-open-away") && !talk.shows("chat-agent-open-explore"))
        #expect(talk.takes("chat-agent-use-explore") && talk.takes("chat-agents-new"))
        #expect(
            talk.reads(
                words(
                    "A new one is a file in \(".codex/agents"): its name, when to use it, its tools, then what it is."))
        )
        #expect(!talk.reads(words("\("Codex") does not say which sub-agents work now.")))
        // None, of an agent that does not say who works, and where it is not known where one goes.
        talk.answers["look"] = #""agents":[],"folder":"/shop/.x","untold":true,"new":false"#
        try await talk.show(page(talk))
        try await talk.until { talk.reads(words("No sub-agent types are set up for this folder yet.")) }
        #expect(talk.reads(words("\("Codex") does not say which sub-agents work now.")) && !talk.shows("chat-agents-new"))
        // Where the computer says why none is made there, that stands in its place.
        let why = "No new sub-agent is made here: .codex/agents leads out of this project, to ~/shared."
        talk.answers["look"] = #""agents":[],"folder":"/shop/.codex/agents","new":false,"why":"\#(why)""#
        try await talk.show(page(talk))
        try await talk.until { talk.reads(ChatWords.sentences(why)) }
        #expect(!talk.shows("chat-agents-new"))
        talk.begin(with: [helper("a", "Survey the retry tests")])
        try await talk.until { talk.reads("Survey the retry tests") }
        #expect(!talk.reads(words("\("Codex") does not say which sub-agents work now.")))
    }

    /// Its name goes before the words that stand in the field, and the
    /// keyboard comes to go on with them: once the page is away, over which
    /// it would lie on the field.
    @Test func aTypeIsUsedByItsNameInTheField() async throws {
        let talk = try await chat(codex, can: ["agents"])
        defer { talk.end() }
        talk.answers["look"] = types
        talk.feed.write("the retry code")
        talk.fleet.open(.agents, of: 5, on: talk.host)
        try await talk.show(page(talk))
        try await talk.press("chat-agent-use-reviewer")
        #expect(talk.feed.draft == words("Use the \("reviewer") sub-agent to ") + "the retry code")
        #expect(talk.fleet.openPages.isEmpty && talk.asked("send").isEmpty)
        #expect(!talk.feed.goesOn && talk.terminal.chatKeyboard == nil)
        try await talk.leavePage()
        try await talk.until { talk.terminal.chatKeyboard != nil }
        #expect(!talk.feed.goesOn)
        // What is typed next goes after the words.
        try await talk.until { talk.caret == talk.feed.draft.utf16.count }
    }

    @Test func aNewOneIsMadeAndWhyNotIsSaidOverTheListThatStays() async throws {
        let talk = try await chat(codex, can: ["agents"])
        defer { talk.end() }
        talk.answers["look"] = types
        try await talk.show(page(talk))
        try await talk.until { talk.takes("chat-agents-new") }
        talk.refuses["new-agent"] = "There are too many new sub-agents already."
        try await talk.press("chat-agents-new")
        try await talk.until { talk.reads(ChatWords.local("There are too many new sub-agents already.")) }
        #expect(talk.reads("reviewer") && !talk.shows("chat-agents-made"))
        talk.refuses = [:]
        talk.answers["new-agent"] = types.replacing("reviewer", with: "new-agent") + #","made":{"name":"new-agent"}"#
        try await talk.press("chat-agents-new")
        try await talk.until { talk.shows("chat-agents-made") }
        #expect(talk.reads(words("Made \("new-agent"): press Open beside it to say what it does.")))
        #expect(talk.takes("chat-agent-open-new-agent") && !talk.shows("chat-agents-refused"))
    }

    /// An answer that comes once the Terminal shows another conversation is
    /// not that one's.
    @Test func aLateAnswerIsNotTakenForAnotherConversation() async throws {
        let talk = try await chat(codex, can: ["agents"], follows: true)
        defer { talk.end() }
        talk.holds = ["look"]
        try await talk.show(page(talk))
        try await talk.until { talk.asked("look").count == 1 }
        let first = try #require(talk.asked("look").last?["key"] as? String)
        let before = talk.feed.hello?.chat
        talk.helloAgain()
        try await talk.until { talk.feed.hello?.chat != before && talk.asked("look").count >= 2 }
        talk.say(#"{"re":"\#(first)",\#(types)}"#)
        try await Task.sleep(for: .milliseconds(200))
        #expect(!talk.reads("reviewer"))
    }

    @Test func theCommandOpensThePageAndOneThatHasNoneSaysSo() async throws {
        let talk = try await chat(codex, can: ["agents", "room"])
        defer { talk.end() }
        talk.feed.write("/agents")
        try await talk.press("chat-send")
        try await talk.until { talk.fleet.openPages.map(\.page) == [.agents] }
        #expect(talk.feed.draft.isEmpty && talk.asked("send").isEmpty)
        // An agent's own command of the same name says more than the total.
        talk.feed.commands = [ChatCommand("/context", "What fills it")]
        #expect(ChatSlash.typed("/context", feed: talk.feed) == nil && ChatSlash.names("/context", feed: talk.feed))
        let none = try await chat((id: "cline", name: "Cline"), can: [])
        defer { none.end() }
        none.answers["commands"] = #""commands":[]"#
        for (typed, said) in [
            ("/context", words("\("Cline") cannot show Context in this chat.")),
            ("/agents", words("\("Cline") cannot show Sub-agents in this chat.")),
        ] {
            none.feed.write(typed)
            try await none.until { none.feed.commandsRead }
            try await none.press("chat-send")
            #expect(none.feed.problemWithSend == said && none.feed.draft == typed && none.asked("send").isEmpty)
        }
    }

    // MARK: What cannot be chosen now

    private let modes: [[String: Any]] = [
        ["id": "default", "name": "Ask", "access": "ask"], ["id": "plan", "name": "Plan", "plan": true],
        [
            "id": "bypass", "name": "Bypass", "access": "full", "about": "Never asks",
            "why": "Only where Claude Code was started with it.",
        ],
    ]

    @Test func aChoiceThatCannotBeMadeStandsDimAndSaysWhy() async throws {
        let talk = try await chat((id: "claude", name: "Claude Code"), can: [])
        defer { talk.end() }
        let why = ChatWords.sentences("Only where Claude Code was started with it.")
        let quiet = ChatWords.sentences("Once it is quiet.")
        talk.options = [["id": "mode", "value": "default", "choices": modes]]
        talk.plan([:])
        try await talk.until { ChatAccess(talk.feed.state) != nil }
        #expect(
            ChatAccess(talk.feed.state)?.items.map(\.why) == [nil, nil, why]
                && ChatAccess(talk.feed.state)?.locked == false)
        try await talk.show(ChatAccessSheet(feed: talk.feed))
        try await talk.until { talk.takes("chat-access-ask") }
        #expect(talk.shows("chat-access-full") && !talk.takes("chat-access-full"))
        #expect(
            talk.label("chat-access-full")?.contains(why) == true
                && talk.label("chat-access-ask")?.contains(why) == false)
        // All of them: none takes a press, and it is said once.
        talk.options = [["id": "mode", "value": "default", "choices": modes, "why": "Once it is quiet."]]
        talk.plan([:])
        try await talk.until { talk.reads(quiet) }
        #expect(!talk.takes("chat-access-ask") && !talk.takes("chat-access-plan"))
    }

    @Test func aModelThatCannotBeChosenSaysWhyInTheSheetAndARefusalIsNotLost() async throws {
        let talk = try await chat((id: "claude", name: "Claude Code"), can: [])
        defer { talk.end() }
        let models: [[String: Any]] = [
            ["id": "a", "name": "Model A"], ["id": "b", "name": "Model B", "why": "Not on this plan."],
        ]
        talk.options = [
            [
                "id": "model", "value": "a", "shown": "Model A", "choices": models,
                "why": "Asking Claude Code for its models…",
            ]
        ]
        talk.plan([:])
        try await talk.until { ChatStart.option(talk.feed.state, "model") != nil }
        #expect(ChatStart.choices(ChatStart.option(talk.feed.state, "model")).map(\.why) == [nil, "Not on this plan."])
        let sheet = ChatStartsWith(host: talk.host, feed: talk.feed, agent: "claude", account: "claude")
        try await talk.show(sheet)
        try await talk.until { talk.reads(ChatWords.sentences("Asking Claude Code for its models…")) }
        #expect(talk.shows("chat-start-model") && !talk.takes("chat-start-model"))
        talk.options = [["id": "model", "value": "a", "shown": "Model A", "choices": models]]
        talk.plan([:])
        try await talk.until { talk.takes("chat-start-model") }
        #expect(!talk.reads(ChatWords.sentences("Asking Claude Code for its models…")))
        // Asked for and refused all the same, why stands over the field.
        talk.refuses["option"] = "Not on this plan."
        sheet.choosing("model", ChatStart.option(talk.feed.state, "model")).wrappedValue = "b"
        try await talk.until { talk.feed.problemWithSend != nil }
        #expect(talk.asked("option").map { $0["value"] as? String } == ["b"])
        #expect(talk.feed.problemWithSend == "Not on this plan.")
    }
}
