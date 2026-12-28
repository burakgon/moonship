import SwiftUI
import Testing
import XCTest

@testable import Moonship
@testable import MoonshipBridge

/// Agents asleep, as the phone offers it, asks before it, tells what came of
/// it and wakes them again.
@MainActor @Suite(.serialized) struct AgentsAsleep {
    fileprivate static func agent(_ id: TerminalID, _ sleep: Sleep, _ says: String = "") -> Facts {
        var facts = Facts(id: id)
        (facts.title, facts.program, facts.app, facts.status) = ("Fix the login", "claude", "claude", "idle")
        (facts.sleep, facts.sleepSays) = (sleep, says)
        return facts
    }

    /// Where an agent's sleep is told: what was said, and what of it stands
    /// there still.
    @MainActor private final class Told {
        private(set) var said = [String](), stands = Set<Int>()
        private(set) var undo: (() -> Void)?

        var voice: SleepVoice {
            { words, _, undo in
                let at = self.said.count
                self.said.append(words)
                self.stands.insert(at)
                self.undo = undo
                return { self.stands.remove(at) }
            }
        }
    }

    fileprivate static let one = #"{"slept":[{"id":1,"freed":671088640}],"asks":[],"stays":[]}"#

    /// A computer with an agent in its Terminal 1, in a window.
    private func computer(_ answers: [String: ([String]) -> String?]) async throws -> (ScriptedComputer, Fleet) {
        let computer = try await ScriptedComputer(["wake": { _ in #"{"waking":[1]}"# }].merging(answers) { $1 })
        let fleet = Fleet(windows: ProfileWindows())
        fleet.computers = [computer.host]
        fleet.focused = computer.host.id
        computer.host.facts[1] = Self.agent(1, .can)
        return (computer, fleet)
    }

    // MARK: What is offered

    @Test func thoseThatCanArePutToSleepAndElseThoseThatSleepAreWoken() {
        let offer = { (agents: Facts...) in SleepOffer(agents) }
        let works = Self.agent(1, .notNow, "Working")
        let can = Self.agent(2, .can)
        let sleeps = Self.agent(3, .asleep)
        let failed = Self.agent(4, .notWoken, "Its conversation is gone.")
        let wakes = Self.agent(5, .waking)
        #expect(offer(can) == .put([2], alone: true))
        // A shell beside it is none that would be asked about.
        #expect(offer(Self.agent(9, .untold), can) == .put([2], alone: true))
        #expect(offer(works, can, sleeps) == .put([2], alone: false))
        #expect(offer(works, sleeps, failed) == .wake([3, 4]))
        // None can now: why the first cannot.
        #expect(offer(wakes, works, Self.agent(6, .notNow, "Asks You")) == .not("Working"))
        #expect(offer(wakes) == .wakes)
        // A shell, a chat, a computer of before: no row at all.
        #expect(offer(Self.agent(9, .untold)) == nil && offer() == nil)
    }

    @Test func aComputersQuietOnesAreAllButTheOneInFront() async throws {
        let (computer, fleet) = try await computer([:])
        defer { computer.stop() }
        let host = computer.host
        host.selected = nil
        #expect(host.sleeping.quiet(in: fleet) == [1])
        for (id, sleep) in [(2, Sleep.can), (3, .notNow), (4, .asleep), (5, .untold)] as [(TerminalID, Sleep)] {
            host.terminals[id] = Terminal(id: id, host: host)
            host.facts[id] = Self.agent(id, sleep)
        }
        host.selected = 1
        fleet.expanded = true
        #expect(host.sleeping.quiet(in: fleet) == [2])
        // In front is what the window shows: nobody is where it shows the list
        // alone, or is at another computer.
        fleet.expanded = false
        fleet.compactColumn = .sidebar
        #expect(host.sleeping.quiet(in: fleet) == [1, 2])
        fleet.expanded = true
        fleet.focused = nil
        #expect(host.sleeping.quiet(in: fleet) == [1, 2])
        // None is quiet: the row is there, and off.
        for id in [1, 2] as [TerminalID] { host.facts[id] = Self.agent(id, .notNow, "Working") }
        #expect(host.sleeping.quiet(in: fleet) == [])
        // A computer that puts none to sleep, and one that is away.
        for id in host.facts.keys { host.facts[id] = Self.agent(id, .untold) }
        #expect(host.sleeping.quiet(in: fleet) == nil)
        host.facts[1] = Self.agent(1, .can)
        host.state = .suspended
        #expect(host.sleeping.quiet(in: fleet) == nil && host.sleeping.offer([1]) == nil)
    }

    // MARK: What it says

    @Test func theQuestionHasALineForEachThingThatIsLost() {
        let line = { (kind: Lost.Kind, names: [String], count: Int) in
            Lost(kind, names: names, count: count).line("Fix the login")
        }
        #expect(
            line(.typed, [], 0) == String(localized: "What you typed in “\("Fix the login")” and did not send is lost.")
        )
        #expect(line(.runs, ["npm"], 1) == String(localized: "\("npm") is still running, and ends."))
        let ends = { (who: String) in String(localized: "\(who) are still running, and end.") }
        let two = { (a: String, b: String) in String(localized: "\(a) and \(b)") }
        #expect(line(.runs, ["npm", "cargo"], 2) == ends(two("npm", "cargo")))
        #expect(line(.runs, ["npm", "cargo", "make"], 3) == ends(two("npm, cargo", "make")))
        #expect(
            line(.runs, ["npm", "cargo", "make", "vite"], 4) == ends(String(localized: "\("npm, cargo") and \(2) more"))
        )
        // Where only how many is known.
        #expect(line(.runs, [], 1) == String(localized: "A command it started is still running, and ends."))
        #expect(line(.runs, [], 2) == String(localized: "\(2) commands it started are still running, and end."))
        #expect(line(.loop, [], 0) == String(localized: "Its loop ends. Type /loop again once it is awake."))
        #expect(line(.later, [], 0) == String(localized: "Its task for later does not run while it sleeps."))
        #expect(
            line(.words, ["--add-dir", "../shared"], 0)
                == String(localized: "It comes back without “\("--add-dir ../shared")”, which it was started with."))
        #expect(
            line(.unseen, [], 0)
                == String(localized: "Moonship cannot see whether something is typed there and not sent."))
        #expect(
            line(.mode, [], 0)
                == String(
                    localized:
                        "Moonship cannot see how it is set now. It comes back as it was started, and asks before it acts."
                ))
    }

    private func told(_ slept: String = "", _ asks: String = "", _ stays: String = "") throws -> SleepTold {
        let words = #"{"slept":[\#(slept)],"asks":[\#(asks)],"stays":[\#(stays)]}"#
        let json = try #require(try JSONSerialization.jsonObject(with: Data(words.utf8)) as? [String: Any])
        return try SleepTold(ChatValue(json))
    }

    @Test func whatCameOfItIsSaidWithTheMemoryThatIsFreeAgain() throws {
        let news = { (told: SleepTold, alone: Bool) in SleepNews(told, alone: alone, names: [1: "Fix the login"]) }
        let slept = #"{"id":1,"freed":671088640}"#
        let more = #"{"id":2,"freed":1258291200}"#
        let asks = { (id: Int) in #"{"id":\#(id),"lost":[{"kind":"typed"}]}"# }
        let name = String(localized: "“\("Fix the login")” is asleep.")
        let free = { (memory: String) in String(localized: "About \(memory) is free again.") }
        let stay = String(localized: "1 stays awake, because something would be lost.")
        let one = try news(told(slept), true)
        #expect(one.said == name + " " + free("640 MB") && one.undo == [1])
        let memory = try #require(SleepNews.memory(671_088_640 + 1_258_291_200))
        let both = try news(told([slept, more].joined(separator: ",")), false)
        #expect(both.said == String(localized: "\(2) agents are asleep.") + " " + free(memory) && both.undo == [1, 2])
        // Too little to be worth a word, and who stays awake.
        #expect(try news(told(#"{"id":1,"freed":1048576}"#, asks(2)), false).said == name + " " + stay)
        // None slept: that some would lose something is no failure.
        #expect(try news(told("", asks(2)), false) == SleepNews(told("", asks(2)), alone: false, names: [:]))
        #expect(try news(told("", asks(2)), false).said == stay)
        #expect(
            try news(told("", [asks(2), asks(3)].joined(separator: ",")), false).said
                == String(localized: "\(2) stay awake, because something would be lost."))
        #expect(try news(told(), false).said == String(localized: "No quiet agent here can be put to sleep."))
        // One alone says why, as a sentence.
        let why = { (words: String) in try news(told("", "", #"{"id":1,"why":"\#(words)"}"#), true).said }
        #expect(try why("Working") == String(localized: "It is working."))
        #expect(try why("Has a Helper") == String(localized: "It has a Helper."))
        // Somebody woke it in that very moment.
        #expect(try why("Waking…") == String(localized: "It is waking."))
        #expect(try why("It has begun to work.") == ChatWords.local("It has begun to work."))
    }

    /// Of several it is only told how many stay awake; what the person has to
    /// do something about is said after that.
    @Test func aFullDiskIsToldOfSeveralToo() throws {
        let full = "There is no room to keep its screen. It stays awake."
        let late = "There was no time left for it. It stays awake."
        let after = { (why: [String], alone: Bool) in
            let stays = why.enumerated().map { #"{"id":\#($0.offset + 2),"why":"\#($0.element)"}"# }
            return try SleepNews.after(told("", "", stays.joined(separator: ",")), alone: alone)
        }
        #expect(try after(["Working"], false) == nil)
        #expect(try after(["Working", full], false) == ChatWords.local(full))
        #expect(try after([late], false) == ChatWords.local(late))
        // One alone has said it already.
        #expect(try after([full], true) == nil)
    }

    @Test func memoryIsSaidInTensAndThenInTenths() {
        let said = { (mb: Double, language: String) in
            SleepNews.memory(UInt64(mb * 1_048_576), locale: Locale(identifier: language))
        }
        #expect(said(49.9, "en") == nil && said(50, "en") == "50 MB" && said(52, "en") == "50 MB")
        #expect(said(638, "en") == "640 MB" && said(994, "en") == "990 MB")
        #expect(said(1000, "en") == "1 GB" && said(1843, "en") == "1.8 GB" && said(1843, "tr") == "1,8 GB")
        #expect(said(2048 * 1024, "en") == "2048 GB")
    }

    // MARK: Putting to sleep

    @Test func oneThatWouldLoseSomethingIsAskedAboutFirstAndThenPutToSleepKnowingIt() async throws {
        let asks = #"{"slept":[],"asks":[{"id":1,"lost":[{"kind":"runs","names":["npm"],"count":1}]}],"stays":[]}"#
        let (computer, fleet) = try await computer(["sleep": { $0.count == 2 ? asks : Self.one }])
        defer { computer.stop() }
        let host = computer.host
        let told = Told()
        host.sleeping.act(try #require(host.sleeping.offer([1])), in: fleet, say: told.voice)
        try await computer.until { fleet.losing != nil }
        let asked = try #require(fleet.losing)
        #expect(asked.name == "Fix the login" && asked.lost == [Lost(.runs, names: ["npm"], count: 1)])
        #expect(told.said.isEmpty)
        // Its answer.
        fleet.losing = nil
        host.sleeping.put([asked.terminal], alone: true, in: fleet, lost: asked.lost, say: asked.say)
        try await computer.until { !told.said.isEmpty }
        #expect(computer.asked("sleep") == [["sleep", "1"], ["sleep", "1", "knowing", "runs"]])
        #expect(
            told.said == [
                String(localized: "“\("Fix the login")” is asleep.") + " "
                    + String(localized: "About \("640 MB") is free again.")
            ])
        #expect(fleet.losing == nil && told.undo != nil)
    }

    @Test func whoWentOnToSomethingElseIsToldThatItStaysAwakeAndNotAskedThere() async throws {
        let asks = #"{"slept":[],"asks":[{"id":1,"lost":[{"kind":"typed"}]}],"stays":[]}"#
        var ready = false
        let (computer, fleet) = try await computer(["sleep": { _ in ready ? asks : nil }])
        defer { computer.stop() }
        let told = Told()
        computer.host.sleeping.put([1], alone: true, in: fleet, say: told.voice)
        try await computer.until { !computer.asked("sleep").isEmpty }
        fleet.homeTab = .inbox
        ready = true
        computer.release()
        try await computer.until { !told.said.isEmpty }
        #expect(fleet.losing == nil)
        #expect(told.said == [String(localized: "1 stays awake, because something would be lost.")] && told.undo == nil)
    }

    @Test func thatTheyArePutToSleepIsSaidOnlyWhereItTakesAMomentAndGoesWithTheAnswer() async throws {
        var ready = false
        let (computer, fleet) = try await computer(["sleep": { _ in ready ? Self.one : nil }])
        defer { computer.stop() }
        let told = Told()
        computer.host.sleeping.put([1], alone: true, in: fleet, say: told.voice)
        try await computer.until { !computer.asked("sleep").isEmpty }
        #expect(told.said.isEmpty)
        try await Task.sleep(for: .milliseconds(700))
        #expect(told.said == [String(localized: "Putting “\("Fix the login")” to sleep…")] && told.stands == [0])
        ready = true
        computer.release()
        try await computer.until { told.said.count == 2 }
        #expect(told.stands == [1])
    }

    @Test func whatToDoSomethingAboutIsSaidOnceTheUndoHadItsTime() async throws {
        let full = "There is no room to keep its screen. It stays awake."
        let some = #"{"slept":[{"id":1,"freed":0}],"asks":[],"stays":[{"id":2,"why":"\#(full)"}]}"#
        let (computer, fleet) = try await computer(["sleep": { _ in some }])
        defer { computer.stop() }
        let told = Told()
        computer.host.sleeping.put([1, 2], alone: false, in: fleet, say: told.voice)
        try await computer.until { told.undo != nil }
        try await Task.sleep(for: NoticeLine.undone - .seconds(1))
        #expect(told.said.count == 1)
        try await computer.until { told.said.count == 2 }
        #expect(told.said.last == ChatWords.local(full))
    }

    @Test func thatOneSleepsIsNoLongerSaidOnceItWakes() async throws {
        let (computer, fleet) = try await computer(["sleep": { _ in Self.one }])
        defer { computer.stop() }
        let host = computer.host
        let told = Told()
        host.sleeping.put([1], alone: true, in: fleet, say: told.voice)
        try await computer.until { told.undo != nil }
        // It is said a moment before its computer tells so.
        host.sleeping.heard()
        #expect(told.stands == [0])
        host.facts[1] = Self.agent(1, .asleep)
        host.sleeping.heard()
        #expect(told.stands == [0])
        // Undo wakes it, which shows at once, and takes the words away.
        told.undo?()
        #expect(host.facts[1]?.sleep == .waking && told.stands.isEmpty)
        try await computer.until { !computer.asked("wake").isEmpty }
        #expect(computer.asked("wake") == [["wake", "1"]])
    }

    // MARK: Waking

    @Test func oneThatCouldNotBeAskedToWakeSleepsAsItDid() async throws {
        let (computer, _) = try await computer(["wake": { _ in "It fell asleep before that was done." }])
        defer { computer.stop() }
        let host = computer.host
        let told = Told()
        let sleeper = Self.agent(1, .asleep, "All 14 tests pass")
        host.facts[1] = sleeper
        host.sleeping.wake([1], say: told.voice)
        #expect(host.facts[1]?.sleep == .waking)
        // One on its way is not called twice.
        host.sleeping.wake([1], say: told.voice)
        try await computer.until { !told.said.isEmpty }
        #expect(host.facts[1] == sleeper && computer.asked("wake").count == 1)
        #expect(told.said == [ChatWords.sentences("It fell asleep before that was done.")] && host.notice == nil)
        // From the keyboard there is no place to say it but the window's own.
        host.sleeping.wake([1])
        try await computer.until { host.notice != nil }
        host.notice = nil
        // One that woke meanwhile is as it is, whatever is asked for.
        host.facts[1] = Self.agent(1, .can)
        host.sleeping.wake([1], say: told.voice)
        #expect(host.facts[1]?.sleep == .can)
    }

    @Test func returnAloneWakesTheAgentOfATerminalAndNothingElseReachesIt() async throws {
        let (computer, _) = try await computer([:])
        defer { computer.stop() }
        try computer.show()
        let host = computer.host
        let terminal = computer.terminal
        host.facts[1] = Self.agent(1, .asleep, "All 14 tests pass")
        #expect(terminal.asleep)
        // Keys, several letters at once, and what is pasted only light its line up.
        terminal.type("a")
        terminal.type("make test")
        #expect(!terminal.paste("make", source: .clipboard) && terminal.stirred == 3)
        #expect(!terminal.composing && terminal.inputIssue == nil)
        // What the app hands it waits in the field, and does not go from there.
        #expect(terminal.paste("Look at this") && terminal.composing && terminal.draft == "Look at this")
        #expect(!terminal.sendDraft(enter: true) && terminal.draft == "Look at this" && terminal.stirred == 4)
        terminal.closeCompose()
        #expect(computer.asked("wake").isEmpty && host.facts[1]?.sleep == .asleep)
        terminal.type("\r")
        #expect(host.facts[1]?.sleep == .waking)
        // A second Return is not passed on, nor asks again.
        terminal.type("\r")
        #expect(terminal.stirred == 5)
        try await computer.until { !computer.asked("wake").isEmpty }
        #expect(computer.asked("wake") == [["wake", "1"]] && computer.typed.isEmpty)
        // Awake, its keys are its own again.
        host.facts[1] = Self.agent(1, .can)
        terminal.type("a")
        try await computer.until { !computer.typed.isEmpty }
        #expect(computer.typed == ["a"] && terminal.stirred == 5)
    }

    @Test func wordsThatDidNotGetThroughBeforeAreNoQuestionWhileTheAgentSleeps() async throws {
        let (computer, _) = try await computer([:])
        defer { computer.stop() }
        try computer.show()
        let (host, terminal) = (computer.host, computer.terminal)
        terminal.inputIssue = .unsent
        #expect(!terminal.canType)
        host.facts[1] = Self.agent(1, .asleep)
        terminal.type("\r")
        #expect(host.facts[1]?.sleep == .waking)
        // And one again once it is awake.
        host.facts[1] = Self.agent(1, .can)
        #expect(!terminal.canType && terminal.inputIssue == .unsent)
    }

    @Test func aKeysBytesSayWhetherTheyAreReturnAlone() {
        let key = { (bytes: String) in SleepersKey(Data(bytes.utf8)) }
        for words in ["\r", "\n", "\u{1b}[13u", "\u{1b}[13;1u", "\u{1b}[13;1:1u", "\u{1b}[57414u", "\u{1b}[13;65u"] {
            #expect(key(words) == .return, "\(words.debugDescription)")
        }
        for words in [
            "a", "ls\r", "\u{1b}", "\u{1b}[A", "\u{1b}[13;2u", "\u{1b}[13;5:1u", "\u{1b}[97u", "\u{1b}[200~x",
        ] {
            #expect(key(words) == .other, "\(words.debugDescription)")
        }
        // A key that goes up, or goes on being held, says nothing.
        for words in ["\u{1b}[13;1:3u", "\u{1b}[13;1:2u", "\u{1b}[97;1:3u"] {
            #expect(key(words) == .letGo, "\(words.debugDescription)")
        }
    }

    /// Its last screen may have had the mouse: nobody is there who scrolls.
    @Test func aFingerReadsTheScreenOfASleeperAndDoesNotScrollItsProgram() throws {
        let screen = Screen(80, 24)
        screen.feed(Data("\u{1b}[?1000h\u{1b}[?1006h\u{1b}[?1049h".utf8))
        #expect(screen.routesPanToProgram(Self.agent(1, .can), direct: true))
        #expect(!screen.routesPanToProgram(Self.agent(1, .asleep), direct: true))
        #expect(!screen.routesPanToProgram(Self.agent(1, .waking), direct: true))
    }

    // MARK: Its alert

    /// That an agent did not wake is a failure, whatever its plan has left:
    /// it waits for no answer that would name its plan.
    @Test func thatOneDidNotWakeIsToldAtOnceAndNotAsItsPlansStop() {
        var told = [String]()
        let alerts = HeldAlerts(wait: .seconds(30))
        let stop = PlanStop(case: .goesOn, until: 1_800_003_600, limit: "5-hour limit")
        alerts.tell = { told.append(Fleet.alerted($0, plan: stop, now: 1_800_000_000)) }
        var failed = Self.agent(1, .notWoken, "Its conversation is gone.")
        failed.status = "error"
        alerts.status(failed)
        #expect(told == [String(localized: "An agent reported an error.")])
        // One put to sleep after its plan stopped it waits for the plan's words.
        failed.sleep = .asleep
        alerts.status(failed)
        #expect(told.count == 1 && alerts.holds(1))
        alerts.release()
        #expect(told.count == 2 && told[1] != told[0])
    }
}

/// The conversation of an agent that sleeps.
@MainActor @Suite(.serialized) struct AChatAsleep {
    private static let asleep = "Asleep. Your next message wakes it."

    /// The note at its end, as the computer tells it.
    private static func note(
        _ of: String, _ words: String, _ tone: String = "plain", _ offers: KeyValuePairs<String, String> = [:]
    ) -> [String: Any] {
        let actions = offers.map { ["id": $0.key, "name": $0.value] }
        var note: [String: Any] = ["id": "asleep", "kind": "note", "tone": tone, "of": of, "text": words]
        note["action"] = actions.first
        note["actions"] = actions.isEmpty ? nil : actions
        return note
    }

    private static let said: [[String: Any]] = [
        ["id": "u1", "kind": "user", "text": "Fix the login"], ["id": "t1", "kind": "turn", "end": "done"],
        ["id": "x1", "kind": "text", "turn": "t1", "text": "All 14 tests pass."],
    ]

    /// What its agent goes by, none of which can be chosen while it sleeps.
    private static func options(why: String?) -> [[String: Any]] {
        let models = [["id": "a", "name": "Model A"], ["id": "b", "name": "Model B"]]
        let efforts = [["id": "low", "name": "Low"], ["id": "high", "name": "High"]]
        let modes: [[String: Any]] = [
            ["id": "default", "name": "Ask", "access": "ask"], ["id": "edits", "name": "Edits", "access": "edits"],
            ["id": "plan", "name": "Plan", "plan": true],
        ]
        let all: [[String: Any]] = [
            ["id": "model", "value": "a", "shown": "Model A", "choices": models],
            ["id": "effort", "value": "high", "shown": "High", "choices": efforts],
            ["id": "mode", "value": "default", "shown": "Ask", "choices": modes],
        ]
        let shut: [String: Any] = why.map { ["locked": true, "why": $0] } ?? [:]
        return all.map { $0.merging(shut) { $1 } }
    }

    /// A choice that is shut stands dim and says why. A press there does
    /// nothing: its Terminal does not open, and its agent sleeps on.
    @Test func aPressOnAChoiceOfASleeperNeitherOpensItsTerminalNorWakesIt() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        talk.host.showTalk(5, as: .chat)
        talk.options = Self.options(why: Self.asleep)
        talk.begin(with: Self.said + [Self.note("asleep", Self.asleep, "plain", ["wake": "Wake"])])
        try await talk.appear()
        try await talk.until { ChatAccess(talk.feed.state)?.why == ChatWords.local(Self.asleep) }
        let why = ChatWords.local(Self.asleep)
        // Every page and menu that holds these choices.
        try await talk.show(
            ChatStartsWith(host: talk.host, feed: talk.feed, agent: "claude", account: "claude"))
        for row in ["chat-start-model", "chat-start-effort"] {
            try await talk.until { talk.shows(row) }
            #expect(!talk.takes(row), "\(row)")
            talk.pressDim(row)
        }
        #expect(talk.reads(why))
        try await talk.show(ChatAccessSheet(feed: talk.feed))
        for row in ["chat-access-ask", "chat-access-edits", "chat-access-plan"] {
            try await talk.until { talk.shows(row) }
            #expect(!talk.takes(row), "\(row)")
            talk.pressDim(row)
        }
        #expect(talk.reads(why))
        // What a press on one that can be chosen does, asked for all the same.
        let page = ChatStartsWith(host: talk.host, feed: talk.feed, agent: "claude", account: "claude")
        page.choosing("model", ChatStart.option(talk.feed.state, "model")).wrappedValue = "b"
        try await Task.sleep(for: .milliseconds(100))
        // What was said and its commands are read as it opens: that wakes nobody.
        #expect(Set(talk.asked.compactMap { $0["do"] as? String }).isSubset(of: ["page", "commands"]))
        #expect(talk.computer.asked("wake").isEmpty)
        #expect(talk.terminal.showsChatView)
        // Once it is awake they are its own again.
        talk.options = Self.options(why: nil)
        talk.begin(with: Self.said)
        try await talk.until { talk.takes("chat-access-edits") }
        try await talk.press("chat-access-edits")
        try await talk.until { !talk.asked("option").isEmpty }
        #expect(talk.asked("option").map { $0["value"] as? String } == ["edits"])
    }

    /// That its plan is used up stands over the field while it sleeps, and
    /// that it goes on at the reset, which is taken back there.
    @Test func thatASleeperGoesOnLaterIsSaidAndTakenBack() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        talk.host.showTalk(5, as: .chat)
        talk.begin(with: Self.said + [Self.note("asleep", Self.asleep, "plain", ["wake": "Wake"])])
        try await talk.appear()
        let reset = (Date.now.timeIntervalSince1970 + 3_600) * 1_000
        func told(_ now: String) -> [String: Any] {
            ["planStop": ["case": now, "until": reset, "limit": "5-hour limit"], "usedUp": ["until": reset]]
        }
        talk.plan(told("used-up"))
        try await talk.until { talk.shows("chat-going-now") }
        #expect(talk.label("chat-going-which")?.hasSuffix(ChatWords.local("5-hour limit")) == true)
        talk.plan(told("goes-on").merging(["goOn": ["at": reset]]) { $1 })
        try await talk.until { talk.shows("chat-going-off") }
        try await talk.press("chat-going-off")
        try await talk.until { talk.asked("go-on").last?["at"] as? String == "off" }
        #expect(talk.computer.asked("wake").isEmpty)
    }

    /// One line at the end says how it stands, with the moon its row has in
    /// the list. Its button wakes it, and only the one that says so shows its
    /// Terminal.
    @Test func theNoteAtTheEndWakesTheAgentAndShowsItsTerminalOnlyWhereItSaysSo() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        talk.host.showTalk(5, as: .chat)
        talk.begin(with: Self.said + [Self.note("asleep", Self.asleep, "plain", ["wake": "Wake"])])
        try await talk.appear()
        try await talk.until { talk.takes("note-action-wake") }
        #expect(talk.reads(ChatWords.sentences(Self.asleep)))
        try await talk.press("note-action-wake")
        #expect(talk.asked("act").map { [$0["id"] as? String, $0["action"] as? String] } == [["asleep", "wake"]])
        #expect(talk.terminal.showsChatView)
        // It wakes: nothing is to be pressed, and its place is the same.
        talk.begin(with: Self.said + [Self.note("waking", "Waking Claude Code…")])
        try await talk.until {
            !talk.shows("note-action-wake") && talk.reads(ChatWords.sentences("Waking Claude Code…"))
        }
        // It did not: why, with both ways on. Nobody wakes it while its
        // computer is away; its Terminal is there all the same.
        talk.begin(
            with: Self.said + [
                Self.note(
                    "asleep", "Claude Code did not wake: Its conversation is gone.", "bad",
                    ["wake": "Try Again", "terminal": "Show Terminal"])
            ])
        try await talk.until { talk.takes("note-action-wake") && talk.takes("note-action-terminal") }
        talk.lose()
        try await talk.until { !talk.takes("note-action-wake") }
        #expect(talk.shows("note-action-wake") && talk.takes("note-action-terminal"))
        try await talk.press("note-action-terminal")
        try await talk.until { !talk.terminal.showsChatView }
    }

    @Test func theNoteHasTheSignOfItsRow() {
        let sign = { (note: [String: Any]) in ChatNote.sign(ChatItem(json: ["at": 1].merging(note) { $1 })!) }
        #expect(sign(Self.note("asleep", Self.asleep)) == .asleep)
        #expect(sign(Self.note("waking", "Waking Claude Code…")) == .waking)
        #expect(sign(Self.note("asleep", "Claude Code did not wake: It said nothing for a minute.", "bad")) == .failed)
        // Awake, and asking before its prompt: it waits for the person, not the moon.
        #expect(sign(Self.note("asks", "Claude Code asks something in the Terminal.")) == nil)
        #expect(sign(["id": "n1", "kind": "note", "of": "compact", "text": "The conversation was compacted."]) == nil)
    }

    /// What is said to one that sleeps goes once it is awake: nothing hurries
    /// it, and nobody says that a turn has to end first.
    @Test func aMessageToASleeperWaitsForItAndCannotBeHurried() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        let waits = String(localized: "Waits")
        let turn = String(localized: "Sent when the turn ends")
        talk.begin(with: Self.said + [Self.note("waking", "Waking Claude Code…")])
        try await talk.appear()
        _ = try await talk.wait("And say why")
        _ = try await talk.wait("Then push it")
        // Nobody works there before it is awake.
        talk.working = false
        talk.plan([:])
        try await talk.until {
            talk.shows("chat-queue-card-1") && talk.reads(waits) && !talk.reads(turn)
                && !talk.shows("chat-queue-now-0") && !talk.shows("chat-queue-send-all")
        }
        // It is awake and at work: now each can go before its turn.
        talk.working = true
        talk.takeAway("asleep")
        try await talk.until {
            talk.shows("chat-queue-now-0") && talk.reads(turn) && talk.shows("chat-queue-send-all")
        }
    }
}

/// In the window, where the Terminal of an agent is in front.
@MainActor final class SleepOverATerminalTests: XCTestCase {
    /// That it sleeps is taken back there as in a chat and in the list.
    func testThatOneSleepsIsTakenBackThere() async throws {
        let stage = try await Stage(["sleep": { _ in AgentsAsleep.one }, "wake": { _ in #"{"waking":[1]}"# }])
        defer { stage.close() }
        let (fleet, host, terminal) = (stage.fleet, stage.host, stage.computer.terminal)
        host.facts[1] = AgentsAsleep.agent(1, .can)
        fleet.compactColumn = .detail
        try await stage.until("No Terminal is in sight") { stage.canvas != nil }
        host.sleeping.put([1], alone: true, in: fleet, say: fleet.sleepVoice(in: terminal))
        try await stage.until("That it sleeps is not said") { fleet.said(in: terminal)?.undo != nil }
        host.facts[1] = AgentsAsleep.agent(1, .asleep)
        host.sleeping.heard()
        try await stage.press("session-undo")
        try await stage.until("Its computer is not asked to wake it") { !stage.computer.asked("wake").isEmpty }
        XCTAssertEqual(stage.computer.asked("wake"), [["wake", "1"]])
        XCTAssertEqual(host.facts[1]?.sleep, .waking)
        XCTAssertNil(fleet.said(in: terminal))
    }

    /// Why it did not wake is read to its end in the largest type, too, with
    /// the way on under it: neither lies over the keys, nor behind them.
    func testWhyOneDidNotWakeStandsOverTheKeysInTheLargestType() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        try stage.computer.show()
        stage.fleet.compactColumn = .detail
        stage.host.facts[1] = AgentsAsleep.agent(
            1, .notWoken, "No conversation found with session ID: 00016a85-1111")
        stage.type(.accessibilityExtraExtraExtraLarge)
        var places: [CGRect] { ["sleep-line", "sleep-wake", "key-bar-add"].compactMap { stage.frame($0) } }
        try await stage.until("It is not said over the keys") { places.count == 3 && places[0].height > 300 }
        // What stands there moves to its place for a moment.
        try await Task.sleep(for: .milliseconds(500))
        XCTAssertLessThanOrEqual(places[0].maxY, places[1].minY, "\(places)")
        XCTAssertLessThanOrEqual(places[1].maxY, places[2].minY, "\(places)")
    }
}
