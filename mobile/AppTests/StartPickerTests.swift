import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// Who starts, and with what (0.27): what a task's form says of the one
/// chosen, what the picker offers, which profile a chat's chip shows, and
/// that every form starts with the words 0.25's did.
@MainActor @Suite struct StartPickerRules {
    private let english = Bundle(for: StartPickerMarker.self)
    private let work = AgentProfile(
        id: "claude@work", agent: "claude", title: "Claude Code · Work", name: "Work", arguments: "--chrome",
        model: "claude-opus-5-5", effort: "high")
    private let claude = AgentProfile(id: "claude", agent: "claude", title: "Claude Code")
    private let pi = AgentProfile(id: "pi", agent: "pi", title: "Pi")
    private let models = [
        ModelChoice(id: "claude-opus-5-5", title: "Opus 5.5", standard: "high", efforts: ["low", "high", "xhigh"]),
        ModelChoice(id: "claude-haiku-5-5", title: "Haiku 5.5", standard: "", efforts: []),
    ]

    @Test func theChipSaysTheModelThenTheEffortAndProfileElseTheAgentOrATerminal() {
        func words(_ profile: AgentProfile?, _ agent: String, _ chosen: ModelSelection, _ list: [ModelChoice]?) -> StartChip {
            StartChip.words(profile: profile, agent: agent, chosen: chosen, models: list, bundle: english)
        }
        let own = AgentStarts.own(work, models: true)
        #expect(words(work, work.id, own, models) == StartChip(main: "Opus 5.5", dim: "High · Work"))
        // Until the list of models is here, the model's own id.
        #expect(words(work, work.id, own, nil) == StartChip(main: "claude-opus-5-5", dim: "High · Work"))
        // A model with no efforts, and the agent's own profile.
        #expect(words(claude, "claude", ModelSelection(id: "claude-haiku-5-5"), models) == StartChip(main: "Haiku 5.5", dim: ""))
        // No model named: the agent's name; the profile's still after it.
        #expect(words(claude, "claude", ModelSelection(), models) == StartChip(main: "Claude Code", dim: ""))
        #expect(words(work, work.id, ModelSelection(), models) == StartChip(main: "Claude Code", dim: "Work"))
        // An agent with no models at all.
        #expect(words(pi, "pi", ModelSelection(), []) == StartChip(main: "Pi", dim: ""))
        // Terminal only.
        #expect(words(nil, "", ModelSelection(), nil) == StartChip(main: "Terminal", dim: ""))
        // A computer of before profiles names its agent alone.
        #expect(words(nil, "codex", ModelSelection(), nil) == StartChip(main: "Codex", dim: ""))
    }

    @Test func thePickerOffersDefaultFirstAndTheEffortsOfTheModelChosen() {
        let choices = ProfileChoices(profile: work, list: models)
        let own = AgentStarts.own(work, models: true)
        #expect(choices.modelItems(own).map(\.id) == ["", "claude-opus-5-5", "claude-haiku-5-5"])
        #expect(choices.effortItems(own).map(\.id) == ["", "low", "high", "xhigh"])
        #expect(choices.effortItems(own).map(\.title).suffix(3) == ["Low", "High", "XHigh"])
        // A model with no efforts has no Effort row.
        #expect(choices.effortItems(ModelSelection(id: "claude-haiku-5-5")).isEmpty)
        #expect(choices.effortItems(ModelSelection()).isEmpty)
        // A model the list does not have is offered as its id.
        let other = ModelSelection(id: "claude-next")
        #expect(choices.modelItems(other).last == MenuChoice(id: "claude-next", title: "claude-next"))
        #expect(choices.modelValue(other) == "claude-next" && choices.modelValue(own) == "Opus 5.5")
        // Another model takes the effort by 0.25's rule.
        #expect(choices.choosing("claude-haiku-5-5", after: own) == ModelSelection(id: "claude-haiku-5-5", effort: ""))
        // Until the list is here the agent is taken to have models; with an empty one it has none.
        #expect(ProfileChoices(profile: work, list: nil).hasModels && !ProfileChoices(profile: pi, list: []).hasModels)
        // Antigravity has no Default effort.
        let agy = AgentProfile(id: "agy", agent: "agy")
        let gemini = [ModelChoice(id: "gemini-neon", title: "Gemini Neon", standard: "high", efforts: ["low", "high"])]
        #expect(ProfileChoices(profile: agy, list: gemini).effortItems(ModelSelection(id: "gemini-neon", effort: "high")).map(\.id) == ["low", "high"])
    }

    @Test func aChatsChipShowsTheProfileItsTerminalRunsIn() {
        // The profile the Sidebar names for the Terminal, else the agent's own.
        #expect(ChatStart.account("claude@work", agent: "claude") == "claude@work")
        #expect(ChatStart.account(nil, agent: "claude") == "claude")
        #expect(ChatStart.account("", agent: "codex") == "codex")
        #expect(ChatStart.account("agy@work", agent: "agy") == "agy@work")
        // A chat goes by its own name; Antigravity's program is agy.
        #expect(ChatStart.agent("antigravity") == "agy" && ChatStart.agent("claude") == "claude")
    }

    @Test func aChatsOwnOptionsAreReadByTheirIds() throws {
        let told = #"""
            {"phase":"quiet","options":[{"id":"model","name":"Model","value":"default","shown":"Opus 5.5","choices":[{"id":"default","name":"Default (recommended)"},{"id":"haiku","name":"Haiku 5.5"}]},{"id":"effort","value":"","shown":"","choices":[{"id":"","name":"Default"},{"id":"high","name":"High"}]},{"id":"mode","value":"default","shown":"Ask before edits","locked":true}]}
            """#
        let state = ChatState(json: try #require(try JSONSerialization.jsonObject(with: Data(told.utf8)) as? [String: Any]))
        #expect(ChatStart.option(state, "model")?["shown"]?.string == "Opus 5.5")
        #expect(ChatStart.option(state, "mode")?["locked"]?.bool == true)
        #expect(ChatStart.option(state, "nothing") == nil && ChatStart.option(nil, "model") == nil)
        #expect(ChatStart.choices(ChatStart.option(state, "model")).map(\.id) == ["default", "haiku"])
        #expect(ChatStart.choices(ChatStart.option(state, "effort")).map(\.id) == ["", "high"])
        #expect(ChatStart.choices(ChatStart.option(state, "mode")).isEmpty)
    }

    /// The three forms start with 0.25's words: a press in "+", Open where
    /// a start is asked first, and the chip's picker for a new workspace.
    @Test func everyFormStartsWithTheWordsOf025() {
        let own = AgentStarts.own(work, models: true)
        let haiku = ModelSelection(id: "claude-haiku-5-5")
        // (1) A press: the profile as set up.
        #expect(AgentStarts.press(work, chat: false, canChat: true) == ["agent:claude@work"])
        #expect(AgentStarts.press(work, chat: true, canChat: true) == ["chat:claude@work"])
        // (2) Asked first: the model and effort where changed; the
        // arguments are the profile's, never said by a start.
        #expect(
            AgentStarts.options(work, chat: false, chosen: haiku, models: true)
                == ["agent:claude@work", "--model", "claude-haiku-5-5"])
        #expect(AgentStarts.options(work, chat: false, chosen: own, models: true) == ["agent:claude@work"])
        // (3)+(4) The picker of a new workspace says the same of the model
        // and effort to `projects create` and `share`.
        #expect(AgentStarts.choice(work, chosen: haiku, models: true) == ["--model", "claude-haiku-5-5"])
        #expect(AgentStarts.choice(work, chosen: own, models: true) == [])
        #expect(AgentStarts.choice(work, chosen: ModelSelection(), models: true) == ["--model", ""])
        #expect(
            AgentStarts.choice(work, chosen: ModelSelection(id: "claude-opus-5-5", effort: "low"), models: true)
                == ["--model", "claude-opus-5-5", "--effort", "low"])
    }
}

private final class StartPickerMarker {}

/// What a form opens with where nothing was chosen in it (0.27).
@MainActor @Suite struct LastStartedRules {
    private let profiles = [
        AgentProfile(id: "claude", agent: "claude"), AgentProfile(id: "claude@work", agent: "claude"),
        AgentProfile(id: "codex", agent: "codex"),
    ]

    private func list(_ rows: [String], computer: String) throws -> ProjectCatalog {
        let json = #"{"version":1,"workspaces":[\#(rows.joined(separator: ","))],"agents":[],"profiles":[]\#(computer)}"#
        return try ProjectCatalog(reading: Data(json.utf8))
    }

    private func row(_ root: String, folder: String? = nil, _ last: String = "") -> String {
        let folder = folder ?? root
        return #"{"id":"\#(folder)","project":"P","root":"\#(root)","name":"P","folder":"\#(folder)","branch":"","terminals":[]\#(last)}"#
    }

    @Test func theProjectsOwnRowFirstThenTheComputerThenAsBefore() throws {
        // A computer that notes nothing, or one of before profiles: as before.
        let before = try list([row("/a")], computer: "")
        #expect(LastStarted(before, root: "/a", profiles: profiles) == LastStarted())
        #expect(LastStarted(before, root: "/a", profiles: nil) == LastStarted())
        let noted = try list(
            [
                row("/a", #","lastStart":{"profile":"claude@work","place":"branch"}"#),
                row("/a", folder: "/w/fix"),
                row("/b", #","lastStart":{"profile":"","place":"folder"}"#),
                row("/c", #","lastStart":{"profile":"claude@gone","place":"folder"}"#),
                row("/d", #","lastStart":{"place":"branch"}"#),
            ], computer: #","lastStart":{"profile":"codex"}"#)
        #expect(LastStarted(noted, root: "/a", profiles: profiles) == LastStarted(profile: "claude@work", place: .main))
        // A Terminal only, in the project's folder.
        #expect(LastStarted(noted, root: "/b", profiles: profiles) == LastStarted(profile: "", place: .folder))
        // A profile no longer there: the computer's; the place stays the project's.
        #expect(LastStarted(noted, root: "/c", profiles: profiles) == LastStarted(profile: "codex", place: .folder))
        #expect(LastStarted(noted, root: "/d", profiles: profiles) == LastStarted(profile: "codex", place: .main))
        // A project never started: the computer's, and no place.
        #expect(LastStarted(noted, root: "/e", profiles: profiles) == LastStarted(profile: "codex"))
        #expect(LastStarted(noted, root: nil, profiles: profiles) == LastStarted(profile: "codex"))
        // Nothing started on the computer yet, or its profile gone: as before.
        let fresh = try list([row("/a")], computer: #","lastStart":{}"#)
        #expect(LastStarted(fresh, root: "/a", profiles: profiles) == LastStarted())
        let gone = try list([row("/a")], computer: #","lastStart":{"profile":"pi"}"#)
        #expect(LastStarted(gone, root: "/a", profiles: profiles) == LastStarted())
    }

    /// A computer that tells its default: the project's own, else the computer's, else the first
    /// that is offered, and never what was only used last.
    @Test func theDefaultLeadsWhateverWasUsedLast() throws {
        let hidden = AgentProfile(id: "claude", agent: "claude", hidden: true)
        let told = try list(
            [
                row("/a", #","lastStart":{"profile":"codex","always":"claude@work","place":"folder"}"#),
                row("/b", #","lastStart":{"profile":"codex","place":"branch"}"#),
                row("/c", #","lastStart":{"profile":"codex","always":"claude@gone"}"#),
                row("/d", #","lastStart":{"profile":"codex","always":""}"#),
            ], computer: #","lastStart":{"profile":"codex","always":"claude"}"#)
        #expect(LastStarted(told, root: "/a", profiles: profiles) == LastStarted(profile: "claude@work", place: .folder))
        #expect(LastStarted(told, root: "/b", profiles: profiles) == LastStarted(profile: "claude", place: .main))
        // One that went, or that no picker offers: the next.
        #expect(LastStarted(told, root: "/c", profiles: profiles).profile == "claude")
        #expect(LastStarted(told, root: "/c", profiles: [hidden] + profiles.dropFirst()).profile == "claude@work")
        // A Terminal only.
        #expect(LastStarted(told, root: "/d", profiles: profiles).profile == "")
        #expect(LastStarted(told, root: nil, profiles: profiles) == LastStarted(profile: "claude"))
        let terminal = try list([row("/a")], computer: #","lastStart":{"profile":"codex","always":""}"#)
        #expect(LastStarted(terminal, root: "/a", profiles: profiles) == LastStarted(profile: ""))
    }

    /// Where work goes: what a person set for the project, else what the
    /// computer says, and never where the last one went.
    @Test func thePlaceIsADefaultToo() throws {
        let rows = [
            row("/a", #","lastStart":{"profile":"codex","place":"branch"}"#),
            row("/b", #","lastStart":{"place":"branch","alwaysPlace":"branch"}"#),
            row("/c", #","lastStart":{"place":"folder","alwaysPlace":"folder"}"#),
            row("/d"),
        ]
        func places(_ computer: String) throws -> [StartPlace?] {
            let list = try list(rows, computer: #","lastStart":{"always":"claude","place":"\#(computer)"}"#)
            return ["/a", "/b", "/c", "/d", nil].map { LastStarted(list, root: $0, profiles: profiles).place }
        }
        #expect(try places("folder") == [.folder, .main, .folder, .folder, .folder])
        #expect(try places("branch") == [.main, .main, .folder, .main, .main])
    }
}

/// What Usage shows of a computer's accounts (0.27).
@MainActor @Suite struct UsageRules {
    private let english = Bundle(for: UsageMarker.self)

    @Test func usageShowsTheAccountsWithAReadingAndSaysWhyOthersAreLeftOut() throws {
        let profiles = [
            AgentProfile(id: "claude", agent: "claude", title: "Claude Code"),
            AgentProfile(id: "claude@work", agent: "claude", title: "Claude Code · Work", name: "Work"),
            AgentProfile(id: "codex", agent: "codex", title: "Codex"),
            AgentProfile(id: "pi", agent: "pi", title: "Pi"),
            AgentProfile(id: "agy", agent: "agy", title: "Antigravity"),
            AgentProfile(id: "opencode", agent: "opencode", title: "OpenCode"),
        ]
        func reading(_ json: String) throws -> PlanReading { try #require(PlanReading(json: json)) }
        var plans = [
            "claude": try reading(#"{"read":100,"plan":"Max","windows":[{"kind":"week","used":19}],"show":0}"#),
            "claude@work": try reading(#"{"read":160,"plan":"Pro","windows":[{"kind":"five_hours","used":3},{"kind":"week","used":88}],"show":1}"#),
            "codex": try reading(#"{"read":100,"problem":"failed","why":"no answer"}"#),
            "pi": try reading(#"{"read":100,"problem":"unsupported","why":""}"#),
            "agy": try reading(#"{"read":100,"problem":"signed out","why":""}"#),
        ]
        #expect(UsageList.shown(profiles, plans: plans).map(\.id) == ["claude", "claude@work"])
        #expect(UsageList.leftOut(profiles, plans: plans, bundle: english) == "Pi runs on its own key. Antigravity is not signed in.")
        // The age is of the oldest reading shown.
        #expect(UsageList.read(UsageList.shown(profiles, plans: plans), plans: plans) == 100)
        // Two profiles of one sign-in are one reading, named by the first (0.27).
        let shared = [
            AgentProfile(id: "claude", agent: "claude", title: "Claude Code"),
            AgentProfile(id: "claude@two", agent: "claude", title: "Claude Code · Two", name: "Two", usageOf: "claude@work"),
            AgentProfile(id: "claude@work", agent: "claude", title: "Claude Code · Work", name: "Work"),
            AgentProfile(id: "agy@two", agent: "agy", title: "Antigravity · Two", name: "Two", usageOf: "agy"),
            AgentProfile(id: "agy", agent: "agy", title: "Antigravity"),
        ]
        plans["claude@two"] = plans["claude@work"]
        plans["agy@two"] = plans["agy"]
        #expect(UsageList.readings(shared).map(\.id) == ["claude", "claude@work", "agy"])
        #expect(UsageList.leftOut(shared, plans: plans, bundle: english) == "Antigravity is not signed in.")
        // No reading anywhere: nothing to say.
        #expect(UsageList.leftOut(profiles, plans: [:]).isEmpty)
        let tr = try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:)))
        #expect(UsageList.leftOut(profiles, plans: plans, bundle: tr) == "Pi kendi anahtarıyla çalışır. Antigravity için giriş yapılmadı.")
    }
}

private final class UsageMarker {}
