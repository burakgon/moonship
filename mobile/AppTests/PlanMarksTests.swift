import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The marks of 0.27: the ring and its percentage beside an account, a
/// limit's row with its bar, tick and time, how old a reading is.
@MainActor @Suite struct PlanMarkRules {
    /// What the table cannot say of a task's schedule is said from its parts
    /// in the computer's own English, as Android says it; a plan's stop names
    /// its limit and the plan's line, each said on its own.
    @Test func aScheduleAndAPlansStopAreSaidFromTheirParts() throws {
        // 1 December 2026, 12:00 on a computer at UTC.
        let now = 1_796_126_400.0
        // In English: no table, the words as the keys say them.
        let plain = ChatWords([:])
        func task(_ shape: ChatValue, _ words: String) throws -> ScheduledTask {
            let value = ChatValue.object([
                "version": .number(1),
                "tasks": .array([
                    .object([
                        "id": .string("t1"), "name": .string("Nightly"), "whenWords": .string(words), "shape": shape,
                        "place": .object(["kind": .string("new"), "folder": .string("/w")]),
                    ])
                ]),
            ])
            return try #require(ScheduledTasks(value)?.tasks.first)
        }
        func weekly(_ days: Int) -> ChatValue { .object(["kind": .string("weekly"), "days": .number(Double(days)), "at": .string("09:30")]) }
        func once(_ date: String) -> ChatValue { .object(["kind": .string("once"), "date": .string(date), "at": .string("09:30")]) }
        let lines: [(ChatValue, String, String)] = [
            (weekly(0x22), "Mondays and Fridays at 09:30", "Mondays and Fridays at 09:30"),
            (weekly(0x2a), "Mondays, Wednesdays and Fridays at 09:30", "Mondays, Wednesdays and Fridays at 09:30"),
            // The table's own rows say these; as they came where it does not.
            (weekly(0x02), "Mondays at 09:30", "Mondays at 09:30"),
            (weekly(0x3e), "Weekdays at 09:30", "Weekdays at 09:30"),
            (once("2026-12-03"), "Once, on Thursday at 09:30", "Once, on Thursday at 09:30"),
            (once("2026-12-21"), "Once, on Monday 21 December at 09:30", "Once, on Monday 21 December at 09:30"),
            (once("2027-01-04"), "Once, on 4 January 2027 at 09:30", "Once, on 4 January 2027 at 09:30"),
            (.object(["kind": .string("cron")]), "As the cron line 0 9 * * 1 says", "As the cron line 0 9 * * 1 says"),
        ]
        for (shape, words, said) in lines {
            #expect(TaskWords.when(try task(shape, words), now: now, zone: 0, words: plain, bundle: english) == said, "\(words)")
        }
        // A day the computer's clock is on already: its zone counts.
        #expect(TaskWords.when(try task(once("2026-12-08"), "x"), now: now, zone: 13 * 3600, words: plain, bundle: english) == "x")
        #expect(
            TaskWords.when(try task(once("2026-12-09"), "x"), now: now, zone: 13 * 3600, words: plain, bundle: english)
                == "Once, on Wednesday 9 December at 09:30")

        func run(_ why: String) throws -> TaskRun {
            let value = ChatValue.object([
                "version": .number(1),
                "runs": .array([.object(["run": .string("r1"), "end": .string("stopped"), "why": .string(why)])]),
            ])
            return try #require(TaskRun.history(value)?.first)
        }
        let reached = "Its agent reached its 5-hour limit, which is no failure: Goes on at 14:00."
        #expect(TaskWords.why(try run(reached), words: plain, bundle: english) == reached)
        for why in ["Its agent's plan stopped it, which is no failure.", "Its agent reached its , which is no failure: x.", "Stopped by you."] {
            #expect(TaskWords.why(try run(why), words: plain, bundle: english) == why)
        }

        // In Turkish, with the engine's table the phone carries.
        let table = try #require(
            Bundle.main.path(forResource: "Engine", ofType: "strings", inDirectory: nil, forLocalization: "tr")
                .flatMap { NSDictionary(contentsOfFile: $0) as? [String: String] })
        let engine = ChatWords(table), tr = try turkish
        func inTurkish(_ shape: ChatValue, _ english: String) throws -> String {
            TaskWords.when(try task(shape, english), now: now, zone: 0, words: engine, bundle: tr)
        }
        #expect(try inTurkish(weekly(0x22), "Mondays and Fridays at 09:30") == "Pazartesi ve Cuma 09:30")
        #expect(try inTurkish(once("2026-12-21"), "Once, on Monday 21 December at 09:30") == "21 Aralık Pazartesi 09:30, bir kez")
        #expect(try inTurkish(once("2027-01-04"), "Once, on 4 January 2027 at 09:30") == "4 Ocak 2027 09:30, bir kez")
        #expect(try inTurkish(once("2026-12-03"), "Once, on Thursday at 09:30") == "Perşembe 09:30, bir kez")
        #expect(
            TaskWords.why(try run("Its agent reached its 5-hour limit, which is no failure: Plan used up until 14:00."), words: engine, bundle: tr)
                == "Ajanı sınırına ulaştı (5 saatlik sınır); bu bir başarısızlık değil: Plan doldu; 14:00 olunca yenilenir.")
    }

    private let english = Bundle(for: PlanMarksMarker.self)
    private var turkish: Bundle {
        get throws { try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:))) }
    }

    private func reading(_ kind: String, _ scope: String, used: Double, resets: String = "null") -> PlanReading? {
        PlanReading(
            json: #"{"read":1,"plan":"Max","windows":[{"kind":"\#(kind)","scope":"\#(scope)","used":\#(used),"resets":\#(resets)}],"show":0}"#)
    }

    /// Every line of 0.25's table of words: the ring's share and ink, and the
    /// limit's row in both languages, in the same ink.
    @Test func aRingAndALimitsRowSayWhatIsLeftInTheInkOfTheWords() throws {
        let tr = try turkish
        let lines: [(String, String, Double, Int, PlanInk, String, String, String, String)] = [
            ("week", "", 76, 24, .waiting, "Week", "24% left", "Haftalık", "%24 kaldı"),
            ("week", "Fable", 86, 14, .waiting, "Fable week", "14% left", "Fable haftalık", "%14 kaldı"),
            ("five_hours", "", 3, 97, .second, "5 hours", "97% left", "5 saatlik", "%97 kaldı"),
            ("month", "", 40, 60, .second, "Month", "60% left", "Aylık", "%60 kaldı"),
            ("other", "Fable", 40, 60, .second, "Fable", "60% left", "Fable", "%60 kaldı"),
            ("other", "", 40, 60, .second, "Plan", "60% left", "Plan", "%60 kaldı"),
            ("week", "", 100, 0, .failed, "Week", "used up", "Haftalık", "bitti"),
            ("week", "", 75.5, 24, .waiting, "Week", "24% left", "Haftalık", "%24 kaldı"),
            ("week", "", 75, 25, .second, "Week", "25% left", "Haftalık", "%25 kaldı"),
        ]
        for (kind, scope, used, left, ink, name, words, ad, kelime) in lines {
            let told = reading(kind, scope, used: used)
            #expect(PlanLeft.of(told, agent: "claude", asking: false) == .share(left, ink), "\(kind) \(used)")
            // The ink of the words of 0.25 for the same reading.
            #expect(PlanWords.row(told, bundle: english)?.ink == ink)
            let window = try #require(told?.windows.first)
            let row = LimitLine(window, now: 1, bundle: english)
            #expect(row.name == name && row.left == words && row.ink == ink, "\(row)")
            #expect(row.share == Double(left) / 100)
            let satır = LimitLine(window, now: 1, bundle: tr)
            #expect(satır.name == ad && satır.left == kelime, "\(satır)")
        }
        #expect(PlanLeft.share(24, .waiting).share == 0.24 && PlanLeft.share(0, .failed).share == 0)
    }

    /// The menu of a chat says a line for each limit of its account's plan, and of more than three
    /// those with the least left.
    @Test func aChatsMenuSaysALineForEachLimitOfItsAccountsPlan() throws {
        func read(_ windows: [String]) -> PlanReading? {
            PlanReading(json: #"{"read":1,"plan":"Max","windows":[\#(windows.joined(separator: ","))],"show":0}"#)
        }
        let five = #"{"kind":"five_hours","scope":"","used":10,"resets":null}"#
        let week = #"{"kind":"week","scope":"","used":19,"resets":null}"#
        let fable = #"{"kind":"week","scope":"Fable","used":6,"resets":null}"#
        let month = #"{"kind":"month","scope":"","used":71,"resets":null}"#
        #expect(ChatAccount.words(read([five, week]), of: "claude", bundle: english) == "5 hours 90% left\nWeek 81% left")
        #expect(
            ChatAccount.words(read([five, week, fable, month]), of: "claude", bundle: try turkish)
                == "5 saatlik %90 kaldı\nHaftalık %81 kaldı\nAylık %29 kaldı")
        #expect(ChatAccount.words(nil, of: "claude", bundle: english) == nil)
    }

    @Test func anAccountWithAProblemSaysItShortOrNothingAndOneAskedShowsTheTrack() throws {
        let tr = try turkish
        // Who is signed in there, where the computer tells it.
        #expect(PlanReading(json: #"{"read":1,"plan":"Max","windows":[],"account":"kim@example.com"}"#)?.who == "kim@example.com")
        #expect(PlanReading(json: #"{"read":1,"plan":"Max","windows":[]}"#)?.who == "")
        let out = PlanReading(json: #"{"read":1,"problem":"signed out","why":""}"#)
        #expect(PlanLeft.of(out, agent: "claude", asking: false, bundle: english) == .words("Not signed in"))
        #expect(PlanLeft.of(out, agent: "agy", asking: true, bundle: tr) == .words("Giriş yapılmadı"))
        // Pi and OpenCode run on a key of their own; another agent that tells none says nothing.
        let none = PlanReading(json: #"{"read":1,"problem":"unsupported","why":""}"#)
        #expect(PlanLeft.of(none, agent: "pi", asking: false, bundle: english) == .words("Pays per use (API key)"))
        #expect(PlanLeft.of(none, agent: "opencode", asking: false, bundle: tr) == .words("Kullandıkça öder (API anahtarı)"))
        #expect(PlanLeft.of(none, agent: "claude", asking: false) == .nothing)
        #expect(PlanLeft.of(PlanReading(json: #"{"read":1,"problem":"failed","why":"x"}"#), agent: "claude", asking: false) == .nothing)
        // Asked for the first time: the track alone; asked again, the last reading stands.
        #expect(PlanLeft.of(nil, agent: "claude", asking: true) == .asking)
        #expect(PlanLeft.of(nil, agent: "claude", asking: false) == .nothing)
        #expect(PlanLeft.of(reading("week", "", used: 19), agent: "claude", asking: true) == .share(81, .second))
        // A reading with no window to show: nothing.
        #expect(PlanLeft.of(PlanReading(json: #"{"read":1,"windows":[]}"#), agent: "codex", asking: false) == .nothing)
        // The sentences where the windows would stand.
        #expect(PlanProblem.sentence(out, agent: "claude", bundle: english) == "Signed out on this computer. Start it in a Terminal to sign in.")
        #expect(PlanProblem.sentence(none, agent: "pi", bundle: english) == "Pi runs on its own key.")
        #expect(PlanProblem.sentence(none, agent: "pi", bundle: tr) == "Pi kendi anahtarıyla çalışır.")
        #expect(PlanProblem.sentence(none, agent: "claude") == nil && PlanProblem.sentence(nil, agent: "claude") == nil)
        #expect(PlanProblem.heading("Max", bundle: english) == "Max plan" && PlanProblem.heading("Max", bundle: tr) == "Max planı")
        #expect(PlanProblem.heading("", bundle: english) == "Plan")
    }

    @Test func aReadingThatCannotBeHadLeavesTheLastOneStanding() throws {
        let last = try #require(reading("week", "", used: 19))
        let failed = try #require(PlanReading(json: #"{"read":9,"problem":"failed","why":"x"}"#))
        let out = try #require(PlanReading(json: #"{"read":9,"problem":"signed out"}"#))
        #expect(PlanReading.kept(last, then: failed) == last)
        #expect(PlanReading.kept(nil, then: failed) == failed)
        // Signing out is news: it is told.
        #expect(PlanReading.kept(last, then: out) == out)
        #expect(last.read == 1 && failed.read == 9)
    }

    /// The tick stands where the share left would be at even use: the time
    /// left of the window over its length, for five hours and a week alone.
    @Test func theTickStandsWhereEvenUseWouldBe() {
        let now: UInt64 = 1_797_577_200
        func at(_ kind: PlanWindow.Kind, _ resets: UInt64?) -> Double? {
            LimitLine.pace(PlanWindow(kind: kind, scope: "", used: 10, resets: resets, binds: false), now: now)
        }
        #expect(at(.fiveHours, now + 9000) == 0.5)
        #expect(at(.week, now + 3 * 86400 + 43200) == 0.5)
        #expect(at(.week, now + 7 * 86400) == 1)
        // Past its time, or later than its length: the ends.
        #expect(at(.fiveHours, now - 60) == 0 && at(.fiveHours, now + 86400) == 1)
        // No time known, or a length not known: none.
        #expect(at(.week, nil) == nil && at(.month, now + 3600) == nil && at(.other, now + 3600) == nil)
    }

    @Test func aLimitsRowSaysWhenItStartsAnewWithoutAnEnding() throws {
        let tr = try turkish
        let zone = TimeZone(identifier: "Europe/Istanbul")!
        let gb = Locale(identifier: "en_GB")
        // Friday 18 December 2026, 10:00 there.
        let now: UInt64 = 1_797_577_200
        func row(_ resets: UInt64?, _ bundle: Bundle) -> String {
            LimitLine(PlanWindow(kind: .week, scope: "", used: 19, resets: resets, binds: false), now: now, zone: zone, locale: gb, bundle: bundle)
                .resets
        }
        #expect(row(now + 3 * 3600, english) == "13:00")
        #expect(row(now + 6 * 86400 + 12 * 3600, english) == "Thu 22:00")
        #expect(row(now + 6 * 86400 + 12 * 3600, tr) == "Per 22:00")
        #expect(row(now + 8 * 86400 + 11 * 3600, english) == "26 Dec")
        #expect(row(now + 8 * 86400 + 11 * 3600, tr) == "26 Aralık")
        #expect(row(nil, english).isEmpty)
    }

    @Test func howOldAReadingIsInBothLanguages() throws {
        let tr = try turkish
        let lines: [(UInt64, String, String)] = [
            (0, "just now", "az önce"), (59, "just now", "az önce"), (60, "1 min ago", "1 dk önce"),
            (4 * 60 + 30, "4 min ago", "4 dk önce"), (3 * 3600, "3 h ago", "3 sa önce"), (2 * 86400, "2 d ago", "2 gün önce"),
        ]
        for (age, en, türkçe) in lines {
            #expect(ReadingAge.words(read: 1000, now: 1000 + age, bundle: english) == en)
            #expect(ReadingAge.words(read: 1000, now: 1000 + age, bundle: tr) == türkçe)
        }
        // A computer's clock a little behind the reading: just now.
        #expect(ReadingAge.words(read: 1000, now: 990, bundle: english) == "just now")
    }

    @Test func aMeterIsCalledShort() throws {
        let tr = try turkish
        func name(_ kind: PlanWindow.Kind, _ scope: String, _ bundle: Bundle) -> String {
            MeterWords.name(PlanWindow(kind: kind, scope: scope, used: 1, resets: nil, binds: false), bundle: bundle)
        }
        #expect(name(.fiveHours, "", english) == "5 h" && name(.fiveHours, "", tr) == "5 sa")
        #expect(name(.week, "", english) == "Week" && name(.week, "", tr) == "Haftalık")
        #expect(name(.week, "Opus", english) == "Opus" && name(.fiveHours, "Opus", english) == "Opus 5 h")
        #expect(name(.other, "", english) == "Limit" && name(.other, "", tr) == "Sınır")
    }

    @Test func anAccountIsItsNameElseWhatFollowsTheAt() {
        #expect(AgentProfile(id: "claude@work", agent: "claude", name: "Work").account == "Work")
        #expect(AgentProfile(id: "claude@work", agent: "claude").account == "work")
        #expect(AgentProfile(id: "claude", agent: "claude").account.isEmpty)
    }
}

private final class PlanMarksMarker {}
