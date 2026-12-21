import Foundation
import Testing

@testable import MoonshipBridge

/// What a phone's task form tells `tasks add` and `tasks edit` (0.30).
@Suite struct TaskFormWords {
    private func task(_ json: String) throws -> ScheduledTask {
        let list = ChatValue(try JSONSerialization.jsonObject(with: Data(#"{"version":1,"tasks":[\#(json)]}"#.utf8)))
        return try #require(ScheduledTasks(list)?.tasks.first)
    }

    @Test func aNewTaskSaysEachKindOfWhenAsTheWindowWritesIt() {
        var form = TaskForm(today: "2026-12-20", project: "/w/app")
        form.at = "09:30"
        form.kind = .once
        #expect(form.line == "once 2026-12-20 09:30")
        form.kind = .every
        form.every = 30
        form.unit = .minutes
        #expect(form.line == "every 30m")
        form.every = 2
        form.unit = .hours
        #expect(form.line == "every 2h")
        // Whole hours are hours, as the computer writes them back.
        form.every = 120
        form.unit = .minutes
        #expect(form.line == "every 2h")
        form.kind = .daily
        #expect(form.line == "daily 09:30")
        form.kind = .weekdays
        #expect(form.line == "weekdays 09:30")
        // The days from Sunday, as the window's line names them.
        form.kind = .weekly
        form.days = 0b000_1011
        #expect(form.line == "weekly sun,mon,wed 09:30")
        form.kind = .monthly
        form.day = 15
        #expect(form.line == "monthly 15 09:30")
        form.kind = .cron
        form.cron = " 0 9 * * 1-5 "
        #expect(form.line == "cron 0 9 * * 1-5")
        // The line goes as one word after --when.
        let add = form.add
        let when = add.firstIndex(of: "--when")
        #expect(when.map { add[$0 + 1] } == "cron 0 9 * * 1-5")
    }

    @Test func aNewTaskSaysWhereItRunsAndAllTheRest() {
        var form = TaskForm(today: "2026-12-20", project: "/w/app")
        form.name = "  Nightly review "
        form.words = "Review the commits."
        form.branch = "main"
        form.profile = "claude@work"
        form.model = "opus"
        form.effort = "high"
        form.may = "edits"
        // A new workspace of the project each run, with its profile.
        #expect(
            form.add == [
                "tasks", "add", "Nightly review", "--words", "Review the commits.", "--when", "weekdays 09:00",
                "--project", "/w/app", "--branch", "main", "--profile", "claude@work", "--model", "opus", "--effort",
                "high", "--may", "edits", "--limit", "30", "--overlap", "skip", "--no-check", "--no-catch-up",
            ])
        // The folder itself, where it is not in Git: no branch; an effort
        // without a model is none.
        form.project = "/w/notes"
        form.branch = ""
        form.model = ""
        form.check = " make check "
        form.limit = 0
        form.overlap = "queue"
        form.catchUp = true
        #expect(
            form.add == [
                "tasks", "add", "Nightly review", "--words", "Review the commits.", "--when", "weekdays 09:00",
                "--project", "/w/notes", "--branch", "", "--profile", "claude@work", "--model", "", "--effort", "",
                "--may", "edits", "--limit", "0", "--overlap", "queue", "--check", "make check", "--catch-up",
            ])
        // One conversation: what that conversation has, nothing of a profile.
        form.inConversation = true
        form.talk = TaskForm.Talk(agent: "codex", id: "s-1", title: "Review")
        #expect(
            form.add == [
                "tasks", "add", "Nightly review", "--words", "Review the commits.", "--when", "weekdays 09:00",
                "--conversation", "codex", "s-1", "--limit", "0", "--overlap", "queue", "--check", "make check",
                "--catch-up",
            ])
    }

    /// A name goes as the computer keeps it, so that the task it makes is
    /// known again by it.
    @Test func aNameGoesAsTheComputerKeepsIt() {
        var form = TaskForm(today: "2026-12-20", project: "/w/app")
        form.name = "  " + String(repeating: "ş", count: 120) + "\n"
        #expect(form.kept == String(repeating: "ş", count: 100) && form.add[2] == form.kept)
        form.name = " \n "
        #expect(form.kept.isEmpty)
    }

    /// A time the computer says alone is read back on its own calendar.
    @Test func aTimeAloneIsReadBackOnTheComputersCalendar() throws {
        // 21 December 2026, 22:30 UTC, a Monday; at +03:00 it is Tuesday.
        let now = 1_797_892_200.0
        func clock(_ words: String, _ zone: Int = 0) -> Double? { TaskSchedule.clock(words, now: now, zone: zone) }
        #expect(clock("Yesterday at 09:30") == 1_797_892_200 - 22.5 * 3600 - 86_400 + 9.5 * 3600)
        #expect(clock("Today at 09:30") == 1_797_892_200 - 22.5 * 3600 + 9.5 * 3600)
        #expect(clock("Today at 09:30", 3 * 3600) == 1_797_892_200 + 1.5 * 3600 + 6.5 * 3600)
        #expect(clock("On Monday 28 December at 09:00") == clock("Today at 09:00").map { $0 + 7 * 86_400 })
        #expect(clock("On 4 January 2027 at 09:30") == 1_799_055_000)
        for words in ["Tomorrow", "Tomorrow at 9:00", "Tomorrow at 25:00", "Someday at 09:00", "Off", ""] {
            #expect(clock(words) == nil, "\(words)")
        }
        // With how far it is, it is a run to come.
        #expect(
            TaskSchedule.moment("Tomorrow at 09:00 (in 10 hours)", now: now, zone: 0)?.at == clock("Tomorrow at 09:00"))
        #expect(TaskSchedule.moment("Tomorrow at 09:00", now: now, zone: 0) == nil)
    }

    @Test func anEditSaysWhatItSawThenOnlyWhatChanged() throws {
        let nightly = try task(
            #"""
            {"id":"0123456789abcdef0123456789abcdef","name":"Nightly","words":"Run the tests","profile":"","model":"opus","effort":"high",
             "place":{"kind":"new","folder":"/w/app","branch":"main"},"when":"every 60m@1797000000","shape":{"kind":"every","every":"1h"},
             "may":"edits","check":"make check","limit":45,"overlap":"queue","catchUp":true,"files":["a.png","b.txt"],
             "edited":"00ff00ff00ff00ff00ff00ff"}
            """#)
        #expect(nightly.edited == "00ff00ff00ff00ff00ff00ff" && nightly.files == 2)
        let base = TaskForm(nightly, today: "2026-12-20")
        #expect(base.kind == .every && base.every == 1 && base.unit == .hours && base.profile == "claude" && base.limit == 45)
        let id = nightly.id, seen = nightly.edited
        // Nothing changed: the interval is not sent again, so it keeps
        // counting from when it was made.
        #expect(base.edit(id, seen: seen, from: base) == ["tasks", "edit", id, "--edited", seen])
        var form = base
        form.words = "Run the tests, then the linter."
        form.limit = 60
        form.check = ""
        form.catchUp = false
        #expect(
            form.edit(id, seen: seen, from: base) == [
                "tasks", "edit", id, "--edited", seen, "--words", "Run the tests, then the linter.", "--limit", "60",
                "--no-check", "--no-catch-up",
            ])
        // A schedule changed goes whole; a model gone takes its effort along.
        form = base
        form.kind = .weekdays
        form.at = "08:15"
        form.model = ""
        form.branch = " "
        #expect(
            form.edit(id, seen: seen, from: base) == [
                "tasks", "edit", id, "--edited", seen, "--when", "weekdays 08:15", "--branch", "", "--model", "",
                "--effort", "",
            ])
        // To one conversation: the conversation alone, nothing of a profile.
        form = base
        form.inConversation = true
        form.may = "full"
        form.talk = TaskForm.Talk(agent: "claude", id: "c-9", title: "Plan")
        #expect(form.edit(id, seen: seen, from: base) == ["tasks", "edit", id, "--edited", seen, "--conversation", "claude", "c-9"])
        // From one: the project, and a branch only where one is given.
        let asked = try task(
            #"""
            {"id":"fedcba9876543210fedcba9876543210","name":"Ask","words":"Go on.","profile":"codex","place":{"kind":"conversation","agent":"codex","id":"s-1","title":"Review"},
             "shape":{"kind":"once","date":"2027-01-04","at":"09:30"},"may":"ask","limit":30,"overlap":"skip"}
            """#)
        let talk = TaskForm(asked, today: "2026-12-20")
        #expect(talk.line == "once 2027-01-04 09:30" && talk.talk?.id == "s-1")
        var moved = talk
        moved.inConversation = false
        moved.project = "/w/app"
        #expect(moved.edit(asked.id, seen: "", from: talk) == ["tasks", "edit", asked.id, "--project", "/w/app"])
        moved.branch = "next"
        moved.may = "plan"
        #expect(
            moved.edit(asked.id, seen: "", from: talk) == [
                "tasks", "edit", asked.id, "--project", "/w/app", "--branch", "next", "--may", "plan",
            ])
        // The same conversation under a new title is no change.
        var renamed = talk
        renamed.talk = TaskForm.Talk(agent: "codex", id: "s-1", title: "Review, again")
        #expect(renamed.edit(asked.id, seen: "", from: talk) == ["tasks", "edit", asked.id])
    }

    @Test func aTaskChangedElsewhereIsTakenAsItIsWithWhatWasTypedHere() throws {
        let before = try task(
            #"{"id":"0123456789abcdef0123456789abcdef","name":"Nightly","words":"Run the tests","place":{"kind":"new","folder":"/w/app","branch":""},"shape":{"kind":"daily","at":"02:00"},"limit":30,"edited":"aaaaaaaaaaaaaaaaaaaaaaaa"}"#
        )
        let now = try task(
            #"{"id":"0123456789abcdef0123456789abcdef","name":"Nightly","words":"Run the tests","place":{"kind":"new","folder":"/w/app","branch":""},"shape":{"kind":"daily","at":"03:00"},"limit":30,"edited":"bbbbbbbbbbbbbbbbbbbbbbbb"}"#
        )
        let base = TaskForm(before, today: "2026-12-20")
        var typed = base
        typed.words = "Run the tests twice."
        let fresh = TaskForm(now, today: "2026-12-20")
        let again = typed.rebased(from: base, onto: fresh)
        // The new time stands, the words typed here stay, and only they go.
        #expect(again.at == "03:00" && again.words == "Run the tests twice.")
        #expect(
            again.edit(now.id, seen: now.edited, from: fresh) == [
                "tasks", "edit", now.id, "--edited", "bbbbbbbbbbbbbbbbbbbbbbbb", "--words", "Run the tests twice.",
            ])
    }
}
