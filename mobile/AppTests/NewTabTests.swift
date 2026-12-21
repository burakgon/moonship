import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// "+" of 0.25: what a plan has left, in words, and the words a start
/// sends its computer (`app/new_tab.rs` on the desktop).
@MainActor @Suite struct NewTabRules {
    private let english = Bundle(for: NewTabMarker.self)
    private var turkish: Bundle {
        get throws { try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:))) }
    }

    @Test func aReadingIsReadWindowByWindowAndWhatIsNotKnownNeverBreaksIt() throws {
        let told = """
            {"read":8,"plan":"Max","windows":[{"kind":"week","scope":"","used":76,"resets":1797627600,"binds":true},\
            {"kind":"week","scope":"Fable","used":86,"resets":1797627600,"binds":false,"colour":"red"},\
            {"kind":"decade","scope":"","used":40.5,"resets":null,"binds":false},{"kind":"month"}],"show":1,"more":{}}
            """
        let reading = try #require(PlanReading(json: told))
        #expect(reading.plan == "Max" && reading.problem == nil)
        #expect(reading.windows.map(\.kind) == [.week, .week, .other])
        #expect(reading.windows.map(\.left) == [24, 14, 59])
        #expect(reading.windows[2].resets == nil && reading.windows[0].binds)
        // One window left unread: `show` would point past what it meant.
        #expect(reading.show == nil)
        let shown = try #require(PlanReading(json: #"{"read":8,"plan":"","windows":[{"kind":"five_hours","scope":"","used":3}],"show":0}"#))
        #expect(shown.shown?.kind == .fiveHours && shown.shown?.left == 97)
        // No `show`, or one past the windows: none is shown.
        #expect(PlanReading(json: #"{"read":8,"windows":[{"kind":"week","used":3}]}"#)?.shown == nil)
        #expect(PlanReading(json: #"{"read":8,"windows":[{"kind":"week","used":3}],"show":4}"#)?.shown == nil)
        // A problem.
        #expect(PlanReading(json: #"{"read":8,"problem":"signed out","why":"no login"}"#)?.problem == .signedOut)
        #expect(PlanReading(json: #"{"read":8,"problem":"unsupported","why":""}"#)?.problem == .unsupported)
        #expect(PlanReading(json: #"{"read":8,"problem":"a new one"}"#)?.problem == .other)
        #expect(PlanReading(json: "Failed") == nil && PlanReading(json: "[]") == nil)
    }

    private func reading(_ kind: String, _ scope: String, used: Double) -> PlanReading? {
        PlanReading(json: #"{"read":1,"plan":"Max","windows":[{"kind":"\#(kind)","scope":"\#(scope)","used":\#(used)}],"show":0}"#)
    }

    @Test func aRowSaysWhatThePlanHasLeftInBothLanguagesAndItsInk() throws {
        let tr = try turkish
        let lines: [(String, String, Double, String, String, PlanInk)] = [
            ("week", "", 76, "Week 24% left", "Haftalık %24 kaldı", .waiting),
            ("week", "Fable", 86, "Fable week 14% left", "Fable haftalık %14 kaldı", .waiting),
            ("five_hours", "", 3, "5 hours 97% left", "5 saatlik %97 kaldı", .second),
            ("month", "", 40, "Month 60% left", "Aylık %60 kaldı", .second),
            ("other", "Fable", 40, "Fable 60% left", "Fable %60 kaldı", .second),
            ("other", "", 40, "Plan 60% left", "Plan %60 kaldı", .second),
            ("week", "", 100, "Week used up", "Haftalık bitti", .failed),
            ("week", "", 75.5, "Week 24% left", "Haftalık %24 kaldı", .waiting),
            ("week", "", 75, "Week 25% left", "Haftalık %25 kaldı", .second),
        ]
        for (kind, scope, used, en, turkish, ink) in lines {
            let told = reading(kind, scope, used: used)
            #expect(PlanWords.row(told, bundle: english)?.words == en)
            #expect(PlanWords.row(told, bundle: tr)?.words == turkish)
            #expect(PlanWords.row(told, bundle: english)?.ink == ink, "\(en)")
        }
        let out = PlanReading(json: #"{"read":1,"problem":"signed out"}"#)
        #expect(PlanWords.row(out, bundle: english)?.words == "signed out")
        #expect(PlanWords.row(out, bundle: tr)?.words == "oturum kapalı")
        #expect(PlanWords.row(out, bundle: english)?.ink == .third)
        // Any other problem, or no answer: nothing.
        #expect(PlanWords.row(PlanReading(json: #"{"read":1,"problem":"failed"}"#), bundle: english) == nil)
        #expect(PlanWords.row(nil, bundle: english) == nil)
    }

    @Test func theOptionsSayWhenEachWindowStartsAnewInThePhonesZone() throws {
        let tr = try turkish
        let zone = TimeZone(identifier: "Europe/Istanbul")!
        // Friday 18 December 2026, 10:00 there.
        let now = Date(timeIntervalSince1970: 1_797_577_200)
        func window(_ used: Double, _ resets: UInt64?) -> PlanWindow {
            PlanWindow(kind: .week, scope: "", used: used, resets: resets, binds: false)
        }
        let saturday: UInt64 = 1_797_627_600  // Sat 00:00 there.
        let today: UInt64 = 1_797_606_000  // 18:00 there.
        let later: UInt64 = 1_797_627_600 + 9 * 86400  // 28 December.
        let gb = Locale(identifier: "en_GB")
        func inEnglish(_ w: PlanWindow) -> String { PlanWords.left(w, now: now, zone: zone, locale: gb, bundle: english) }
        func inTurkish(_ w: PlanWindow) -> String { PlanWords.left(w, now: now, zone: zone, locale: gb, bundle: tr) }
        #expect(inEnglish(window(76, saturday)) == "24% left · resets Sat 00:00")
        #expect(inTurkish(window(76, saturday)) == "%24 kaldı · Cmt 00:00'da sıfırlanır")
        #expect(inEnglish(window(100, saturday)) == "used up · resets Sat 00:00")
        #expect(inTurkish(window(100, saturday)) == "bitti · Cmt 00:00'da sıfırlanır")
        #expect(inEnglish(window(76, today)) == "24% left · resets 18:00")
        #expect(inTurkish(window(76, today)) == "%24 kaldı · 18:00'de sıfırlanır")
        #expect(inEnglish(window(76, later)) == "24% left · resets 28 Dec")
        #expect(inTurkish(window(76, later)) == "%24 kaldı · 28 Aralık'ta sıfırlanır")
        #expect(inEnglish(window(76, nil)) == "24% left" && inTurkish(window(100, nil)) == "bitti")
        #expect(PlanWords.name(window(1, nil), bundle: tr) == "Haftalık")
        // The row's window first, then the rest in the computer's order.
        let reading = try #require(PlanReading(json: #"{"read":1,"windows":[{"kind":"week","used":1},{"kind":"month","used":2},{"kind":"five_hours","used":3}],"show":1}"#))
        #expect(PlanWords.ordered(reading).map(\.kind) == [.month, .week, .fiveHours])
    }

    private let work = AgentProfile(
        id: "claude@work", agent: "claude", title: "Claude Code · Work", name: "Work", arguments: "--chrome",
        model: "claude-haiku-5-5", effort: "high")
    private let agyWork = AgentProfile(id: "agy@work", agent: "agy", name: "Work")

    @Test func aPressInTheListStartsTheProfileAsTheControlSays() {
        #expect(AgentStarts.press(agyWork, chat: true, canChat: true) == ["chat:antigravity@work"])
        #expect(AgentStarts.press(agyWork, chat: false, canChat: true) == ["agent:agy@work"])
        #expect(AgentStarts.press(work, chat: true, canChat: true) == ["chat:claude@work"])
        let claude = AgentProfile(id: "claude", agent: "claude")
        #expect(AgentStarts.press(claude, chat: true, canChat: true) == ["chat:claude"])
        // An agent that cannot be a chat there starts in a Terminal.
        let pi = AgentProfile(id: "pi", agent: "pi")
        #expect(AgentStarts.press(pi, chat: true, canChat: false) == ["agent:pi"])
        // A computer of before profiles: as 0.24 started it.
        #expect(AgentStarts.earlier("agy", chat: true, canChat: true) == ["chat:antigravity"])
        #expect(AgentStarts.earlier("codex", chat: false, canChat: true) == ["codex"])
        #expect(AgentStarts.earlier("pi", chat: true, canChat: false) == ["pi"])
    }

    @Test func theOptionsSendTheModelAndEffortOnlyWhereThePersonChangedThem() {
        let own = AgentStarts.own(work, models: true)
        #expect(own == ModelSelection(id: "claude-haiku-5-5", effort: "high"))
        func words(_ profile: AgentProfile, chat: Bool = false, _ chosen: ModelSelection, models: Bool = true) -> [String] {
            AgentStarts.options(profile, chat: chat, chosen: chosen, models: models)
        }
        // Unchanged: the profile's own are used, its arguments too, unsaid.
        #expect(words(work, own) == ["agent:claude@work"])
        // Another model: both words, or the model alone at Default effort.
        #expect(
            words(work, ModelSelection(id: "claude-opus-5-5", effort: "max"))
                == ["agent:claude@work", "--model", "claude-opus-5-5", "--effort", "max"])
        #expect(
            words(work, chat: true, ModelSelection(id: "claude-opus-5-5"))
                == ["chat:claude@work", "--model", "claude-opus-5-5"])
        // Only the effort changed: both are said.
        #expect(
            words(work, ModelSelection(id: "claude-haiku-5-5", effort: "low"))
                == ["agent:claude@work", "--model", "claude-haiku-5-5", "--effort", "low"])
        // Back to Default: said by the start itself, an empty model and no effort.
        let back = words(work, ModelSelection())
        #expect(back == ["agent:claude@work", "--model", ""])
        #expect(words(work, chat: true, ModelSelection()) == ["chat:claude@work", "--model", ""])
        // A profile that names no model, left at Default: no word; an effort alone is forgotten.
        let plain = AgentProfile(id: "codex", agent: "codex", effort: "high")
        #expect(words(plain, ModelSelection()) == ["agent:codex"])
        // An agent that has efforts but no models.
        #expect(
            words(AgentProfile(id: "pi", agent: "pi"), ModelSelection(effort: "high"), models: false)
                == ["agent:pi", "--model", "", "--effort", "high"])
        // Where a workspace is made: the same words after the agent, Default too.
        #expect(AgentStarts.choice(work, chosen: ModelSelection(id: "claude-opus-5-5"), models: true) == ["--model", "claude-opus-5-5"])
        #expect(AgentStarts.choice(work, chosen: own, models: true) == [])
        #expect(AgentStarts.choice(work, chosen: ModelSelection(), models: true) == ["--model", ""])
    }

    @Test func aRowSaysWhatAPressStartsAndToVoiceOverThePlanFirst() {
        let models = [ModelChoice(id: "claude-haiku-5-5", title: "Haiku 5.5", standard: "high", efforts: ["low", "high"])]
        let reading = PlanReading(json: #"{"read":1,"windows":[{"kind":"week","used":76}],"show":0}"#)
        // A model and a plan: under the name the model; to VoiceOver the plan first, in 0.25's words.
        let row = NewTabRow(work, plan: reading, models: models, bundle: english)
        #expect(row.plan?.words == "Week 24% left" && row.plan?.ink == .waiting)
        // Then the profile's own arguments, which go with every start (0.27).
        #expect(row.starts == "Haiku 5.5 · High" && row.arguments == "--chrome")
        #expect(row.words == "Week 24% left, Haiku 5.5 · High, --chrome")
        // Until the models list is here, the model's own id: nothing moves when it comes.
        #expect(NewTabRow(work, plan: reading, models: nil, bundle: english).starts == "claude-haiku-5-5 · High")
        // A profile that names no model starts the agent's own choice.
        let codex = NewTabRow(AgentProfile(id: "codex", agent: "codex"), plan: nil, models: nil, bundle: english)
        #expect(codex.starts == "Default" && codex.model.isEmpty && codex.arguments.isEmpty && codex.words == "Default")
        let tr = try? turkish
        #expect(NewTabRow(AgentProfile(id: "pi", agent: "pi"), plan: nil, models: nil, bundle: tr ?? english).starts == "Varsayılan")
        // One signed out cannot start: it says so in place of the model.
        let out = PlanReading(json: #"{"read":1,"problem":"signed out","why":""}"#)
        #expect(NewTabRow(work, plan: out, models: models, bundle: english).starts == "Not signed in")
        #expect(NewTabRow(work, plan: out, models: models, bundle: english).arguments == "--chrome")
        #expect(NewTabRow(work, plan: out, models: models, bundle: tr ?? english).starts == "Giriş yapılmadı")
    }

    @Test func aChatsModeHasAShortWordWhereItIsTheEnginesOwn() throws {
        #expect(ChatModeWord.short("Ask before edits", bundle: english) == "Asks")
        #expect(ChatModeWord.short("Edit without asking", bundle: english) == "Edits")
        #expect(ChatModeWord.short("Plan first", bundle: english) == "Plan")
        #expect(ChatModeWord.short("Bypass permissions", bundle: try turkish) == "Atla")
        #expect(ChatModeWord.short("Ask before edits", bundle: try turkish) == "Sorar")
        // An agent's own words, or short already: none.
        #expect(ChatModeWord.short("Full access", bundle: english) == nil)
        #expect(ChatModeWord.short("Default", bundle: english) == nil)
    }

    @Test func antigravityAlwaysSaysALevelAndTheOthersMayLeaveItToTheirModel() {
        let agy = [
            ModelChoice(id: "gemini-neon", title: "Gemini Neon", standard: "high", efforts: ["low", "high"]),
            ModelChoice(id: "gemini-carbon", title: "Gemini Carbon", standard: "", efforts: ["medium"]),
            ModelChoice(id: "gemini-flat", title: "Gemini Flat", standard: "", efforts: []),
        ]
        #expect(!ModelSelection.offersDefaultEffort("agy") && ModelSelection.offersDefaultEffort("claude"))
        // A model with levels takes its own level, or its first.
        #expect(ModelSelection().choosing("gemini-neon", in: agy, agent: "agy") == ModelSelection(id: "gemini-neon", effort: "high"))
        #expect(ModelSelection().choosing("gemini-carbon", in: agy, agent: "agy") == ModelSelection(id: "gemini-carbon", effort: "medium"))
        // A level already chosen stays where the model has it.
        #expect(
            ModelSelection(id: "gemini-neon", effort: "low").choosing("gemini-neon", in: agy, agent: "agy")
                == ModelSelection(id: "gemini-neon", effort: "low"))
        #expect(ModelSelection().choosing("gemini-flat", in: agy, agent: "agy") == ModelSelection(id: "gemini-flat"))
        #expect(ModelSelection(id: "gemini-neon", effort: "low").choosing("", in: agy, agent: "agy") == ModelSelection())
        // Every other agent keeps Default.
        #expect(ModelSelection().choosing("gemini-neon", in: agy, agent: "claude") == ModelSelection(id: "gemini-neon"))
        // So a start of Antigravity says the model and its level.
        #expect(
            AgentStarts.options(agyWork, chat: true, chosen: ModelSelection().choosing("gemini-neon", in: agy, agent: "agy"), models: true)
                == ["chat:antigravity@work", "--model", "gemini-neon", "--effort", "high"])
    }

    @Test func aTerminalOfAnotherProfileIsCalledByItsTitleWhereItsMakersNameWouldBe() {
        var facts = Facts(id: 7)
        facts.program = "claude"
        facts.app = "claude-code"
        var layout = Sidebar()
        layout.rows = [.terminal(7)]
        layout.profiles = [7: "claude@work"]
        let row = Projects.Row(workspace: nil, folder: "/w", terminals: [7])
        var list = ListComputer(rows: [row], facts: [7: facts], layout: layout, profiles: [7: "Claude Code · Work"])
        let agent = list.entries(now: nil).flatMap(\.agents).first
        #expect(agent?.name == "Claude Code · Work" && agent?.maker == "Claude Code · Work")
        #expect(agent?.mark == "claude")
        // One that names itself keeps its name; its maker is the profile.
        list.facts[7]?.title = "Fix the list"
        let named = list.entries(now: nil).flatMap(\.agents).first
        #expect(named?.name == "Fix the list" && named?.line == "Claude Code · Work")
        // Without a profile, as before.
        list.profiles = [:]
        let plain = list.entries(now: nil).flatMap(\.agents).first
        #expect(plain?.name == "Fix the list" && plain?.line == "Claude Code" && plain?.maker == "Claude Code")
    }
}

private final class NewTabMarker {}
