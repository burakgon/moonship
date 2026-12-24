import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

@MainActor @Suite struct TaskBookTests {
    /// A task as its computer tells it.
    private func task(_ id: String, _ name: String = "Nightly", _ rest: String = #""on":true"#) -> String {
        #"{"id":"\#(id)","name":"\#(name)","words":"Run the tests","place":{"kind":"new","folder":"/w/orbit"},"edited":"00ff",\#(rest)}"#
    }
    private func list(_ tasks: String..., now: Int = 1_797_000_000) throws -> ChatValue {
        try told(#"{"version":1,"now":\#(now),"zone":0,"tasks":[\#(tasks.joined(separator: ","))]}"#)
    }
    private func store() -> UserDefaults {
        let name = "task-tests-" + UUID().uuidString
        return UserDefaults(suiteName: name)!
    }

    // MARK: Where its runs work

    /// A folder without Git that holds repositories gives each run a branch
    /// in every one of them: nobody's only copy is worked on.
    @Test func onlyAFolderThatHoldsNoRepositoryIsWorkedInItself() async throws {
        func rows(_ name: String, _ change: (inout [String: Any]) -> Void = { _ in }) throws -> [ProjectWorkspace] {
            var list = try Told.repositories("lists", name)
            var rows = try #require(list["workspaces"] as? [[String: Any]])
            change(&rows[0])
            list["workspaces"] = rows
            return try ProjectCatalog(reading: Data(Told.text(list).utf8)).workspaces
        }
        let all =
            try rows("inside a folder").prefix(1) + rows("one")
            + rows("inside a folder") { $0["repositories"] = nil }.prefix(1)
        #expect(all.map(\.project) == ["acme", "orbit", "notes", "acme"])
        #expect(all.map { TaskWords.inFolder($0.root, of: $0, task: nil) } == [false, false, true, true])
        // One that is there goes on where it worked, though repositories came
        // into its folder since: its computer tells that of it.
        let (acme, orbit, bare) = (all[0], all[1], all[3])
        let (new, folder) = (#"{"kind":"new","folder":"/w/orbit"}"#, #""notInGit":true"#)
        func at(_ place: String, _ told: String) -> String { told.replacing(new, with: place) }
        let there = #"{"kind":"new","folder":"\#(acme.root)"}"#
        let talk = #"{"kind":"conversation","agent":"claude","id":"c1","title":"Nightly","folder":"\#(acme.root)"}"#
        let book = TaskBook()
        let told = try list(
            task("t1", "Nightly", folder), task("t2"), at(there, task("t3", "Nightly", folder)), at(there, task("t4")),
            at(talk, task("t5", "Nightly", folder)))
        #expect(await book.read { _ in .success(told) })
        let (kept, made) = (try #require(book.task("t3")), try #require(book.task("t4")))
        let spoken = try #require(book.task("t5"))
        #expect(TaskWords.inFolder(acme.root, of: acme, task: kept))
        #expect(!TaskWords.inFolder(bare.root, of: bare, task: made))
        // Given another project it does as a new one there, and so does one
        // that spoke in a conversation.
        #expect(!TaskWords.inFolder(orbit.root, of: orbit, task: kept))
        #expect(!TaskWords.inFolder(acme.root, of: acme, task: spoken))
        // Of a project the list has not, by the same words, as long as it is
        // for that folder.
        let (plain, other) = (try #require(book.task("t1")), try #require(book.task("t2")))
        #expect(TaskWords.inFolder("/w/orbit", of: nil, task: plain))
        #expect(!TaskWords.inFolder("/w/other", of: nil, task: plain))
        #expect(!TaskWords.inFolder("/w/orbit", of: nil, task: other))
        #expect(!TaskWords.inFolder("/w/orbit", of: nil, task: nil))
    }

    // MARK: The book

    /// A list asked for first and told last is old news.
    @Test func aLateListDoesNotReplaceANewerOne() async throws {
        let mac = AskedComputer { _ in .failure(.silence) }
        let book = TaskBook()
        let old = try list(task("t1", "Old"))
        let new = try list(task("t1", "New"))
        mac.holds = { _ in true }
        mac.answers = { _ in .success(old) }
        async let first = book.read(mac.ask)
        await mac.held(1)
        mac.answers = { _ in .success(new) }
        async let second = book.read(mac.ask)
        await mac.held(2)
        mac.letGo(1)
        #expect(await second)
        mac.letGo()
        #expect(await first == false && book.task("t1")?.name == "New")
    }

    /// A list that did not come leaves the one before, and says so.
    @Test func aListThatDoesNotComeLeavesTheOneBefore() async throws {
        let tasks = try list(task("t1"))
        let mac = AskedComputer { _ in .success(tasks) }
        let book = TaskBook()
        await book.read(mac.ask)
        mac.answers = { _ in .failure(.silence) }
        await book.read(mac.ask)
        #expect(book.tasks.count == 1 && book.stale)
        mac.answers = { _ in .success(tasks) }
        await book.read(mac.ask)
        #expect(!book.stale)
        // One of before scheduled tasks says what to do.
        let older = TaskBook()
        await older.read { _ in .failure(Refusal("Unknown Projects command.")) }
        #expect(older.older && older.tasks.isEmpty)
    }

    /// Runs that did not come are said to be missing until they do; the
    /// newest is known from the list all the same.
    @Test func runsThatDoNotComeAreToldApartFromNone() async throws {
        func answer(_ runs: String) throws -> ChatValue { try told(#"{"version":1,"runs":[\#(runs)]}"#) }
        let first = try list(task("t1", "Nightly", #""on":true,"last":{"run":"r2","end":"done"}"#))
        let mac = AskedComputer { $0[1] == "history" ? .failure(.silence) : .success(first) }
        let book = TaskBook()
        await book.read(mac.ask)
        await book.history("t1", mac.ask)
        #expect(book.untold == ["t1"])
        #expect(try book.runs(of: #require(book.task("t1"))).map(\.id) == ["r2"])
        // Asked again, that is said no longer.
        let two = try answer(#"{"run":"r2","end":"done"},{"run":"r1","end":"failed"}"#)
        mac.answers = { _ in .success(two) }
        mac.holds = { _ in true }
        async let again: Void = book.history("t1", mac.ask)
        await mac.held(1)
        #expect(book.untold.isEmpty)
        mac.letGo()
        await again
        #expect(try book.runs(of: #require(book.task("t1"))).map(\.id) == ["r2", "r1"])
        // One that began since is told with the list; what was read stays.
        let next = try list(task("t1", "Nightly", #""on":true,"last":{"run":"r3","end":"running"}"#))
        mac.holds = { _ in false }
        mac.answers = { $0[1] == "history" ? .failure(.silence) : .success(next) }
        await book.read(mac.ask)
        await book.history("t1", mac.ask)
        #expect(try book.runs(of: #require(book.task("t1"))).map(\.id) == ["r3", "r2", "r1"])
        #expect(book.untold == ["t1"])
        // One lost with the connection is asked for over the next.
        await book.history("t1", mac.ask, here: { false })
        #expect(book.untold.isEmpty)
    }

    /// The switch stands as it was pressed last, however fast; the presses
    /// between are not sent.
    @Test func theLastPressOfASwitchIsTheOneThatStands() async throws {
        var on = true
        let tasks: (Bool) throws -> ChatValue = { try self.list(self.task("t1", "Nightly", #""on":\#($0)"#)) }
        let mac = AskedComputer { _ in .failure(.silence) }
        mac.answers = { words in
            if words[1] == "pause" { on = false }
            if words[1] == "resume" { on = true }
            return (try? tasks(on)).map { .success($0) } ?? .failure(.silence)
        }
        let book = TaskBook()
        await book.read(mac.ask)
        mac.holds = { $0[1] == "pause" }
        async let off = book.turn("t1", false, mac.ask)
        await mac.held(1)
        // Pressed twice more while the first is on its way.
        #expect(await book.turn("t1", true, mac.ask) == nil)
        #expect(await book.turn("t1", false, mac.ask) == nil)
        #expect(await book.turn("t1", true, mac.ask) == nil)
        #expect(try book.isOn(#require(book.task("t1"))))
        mac.letGo()
        #expect(await off == nil)
        #expect(mac.count("tasks pause") == 1 && mac.count("tasks resume") == 1)
        #expect(try book.isOn(#require(book.task("t1"))) && book.wishes.isEmpty)
    }

    @Test func aRefusedSwitchGoesBackAndALostAnswerIsNoRefusal() async throws {
        let on = try list(task("t1"))
        let off = try list(task("t1", "Nightly", #""on":false"#))
        let mac = AskedComputer { $0[1] == "pause" ? .failure(Refusal("No.")) : .success(on) }
        let book = TaskBook()
        await book.read(mac.ask)
        #expect(await book.turn("t1", false, mac.ask) == Refusal("No."))
        #expect(try book.isOn(#require(book.task("t1"))))
        // The computer did it, and its answer was lost on the way.
        mac.answers = { $0[1] == "pause" ? .failure(.silence) : .success(off) }
        #expect(await book.turn("t1", false, mac.ask) == nil)
        #expect(try !book.isOn(#require(book.task("t1"))))
    }

    /// One task's order does not hold up another's, and is not given twice.
    @Test func eachTaskIsOnAnOrderOfItsOwn() async throws {
        let tasks = try list(task("t1"), task("t2"))
        let mac = AskedComputer { _ in .success(tasks) }
        let book = TaskBook()
        await book.read(mac.ask)
        mac.holds = { $0 == ["tasks", "stop", "t1"] }
        async let first = book.act("stop", "t1", mac.ask, pauses: [])
        await mac.held(1)
        #expect(book.orders == ["t1": "stop"])
        #expect(await book.act("stop", "t1", mac.ask, pauses: []) == nil)
        #expect(await book.act("stop", "t2", mac.ask, pauses: []) != nil)
        mac.letGo()
        #expect(await first != nil && book.orders.isEmpty)
        #expect(mac.count("tasks stop t1") == 1 && mac.count("tasks stop t2") == 1)
    }

    /// Run Now is not over once the computer took it: the run shows a
    /// moment after.
    @Test func aRunIsFollowedUntilItShows() async throws {
        let before = try list(task("t1", "Nightly", #""on":true,"last":{"run":"r1","end":"done"}"#))
        let after = try list(task("t1", "Nightly", #""on":true,"running":true,"last":{"run":"r2","end":"running"}"#))
        let runs = try told(#"{"version":1,"runs":[{"run":"r1","end":"done"}]}"#)
        var reads = 0
        let mac = AskedComputer { words in
            switch words[1] {
            case "list":
                reads += 1
                return .success(reads > 2 ? after : before)
            case "history": return .success(runs)
            default: return .success(.object([:]))
            }
        }
        let book = TaskBook()
        await book.read(mac.ask)
        var taken = 0
        _ = await book.act("run", "t1", mac.ask, pauses: [.zero, .zero, .zero]) { taken += 1 }
        #expect(taken == 1 && book.task("t1")?.running == true && book.orders.isEmpty)
        // It stops asking once the run shows.
        #expect(mac.count("tasks list") == 3)
    }

    // MARK: The form

    private func form(_ name: String, _ words: String = "Run the tests") -> TaskForm {
        var form = TaskForm(today: "2026-12-20", project: "/w/orbit")
        form.name = name
        form.words = words
        return form
    }

    /// What was written stays: under another form, through the end of the
    /// app, and is back where it was left.
    @Test func whatWasWrittenComesBack() throws {
        let store = store()
        let mac = UUID()
        let draft = TaskDraft(store: store)
        draft.begin(on: mac, form: form(""))
        #expect(!draft.changed && store.data(forKey: "task-draft") == nil)
        draft.form.name = "Weekly report"
        // Another is begun over it.
        draft.begin(on: mac, form: form(""))
        #expect(draft.form.name.isEmpty && !draft.back)
        draft.form.name = "Second"

        let again = TaskDraft(store: store)
        #expect(again.resume { $0.computer == mac && $0.editing == nil })
        #expect(again.form.name == "Second" && again.back)
        again.end()
        #expect(again.resume { $0.editing == nil } && again.form.name == "Weekly report")
        again.end()
        #expect(!again.resume { _ in true } && store.data(forKey: "task-draft") == nil)
    }

    /// An edit never writes over a new task's words, nor over another task's.
    @Test func eachTasksEditIsKeptApart() throws {
        let store = store()
        let mac = UUID()
        func read(_ id: String) throws -> ScheduledTask {
            try #require(ScheduledTasks(list(task(id)))?.tasks.first)
        }
        let one = try read("t1")
        let two = try read("t2")
        let draft = TaskDraft(store: store)
        draft.begin(on: mac, form: form(""))
        draft.form.name = "New one"
        draft.begin(on: mac, form: TaskForm(one, today: "2026-12-20"), editing: one)
        draft.form.limit = 60
        draft.begin(on: mac, form: TaskForm(two, today: "2026-12-20"), editing: two)
        // Nothing was changed in the last: it is not kept.
        #expect(draft.resume { $0.editing == "t1" } && draft.form.limit == 60 && draft.editing == "t1")
        #expect(draft.resume { $0.editing == nil } && draft.form.name == "New one")
        #expect(!draft.resume { $0.editing == "t2" })
    }

    /// A task that runs once is for the day its time comes next on its
    /// computer's clock, and goes with the time until a later day is chosen.
    @Test func aOnceIsForTheDayItsTimeComesNext() async throws {
        // 31 December 2026, 18:30 UTC: 21:30 there.
        let there = try told(#"{"version":1,"now":1798741800,"zone":10800,"tasks":[]}"#)
        let book = TaskBook()
        await book.read { _ in .success(there) }
        let draft = TaskDraft(store: store())
        draft.begin(on: UUID(), form: TaskForm(today: book.today, project: "/w/orbit"))
        #expect(draft.form.date == "2026-12-31" && draft.form.at == "09:00")
        draft.take(.once, by: book)
        #expect(draft.form.line == "once 2027-01-01 09:00")
        // Still ahead today, and at this very minute no more.
        draft.take(at: "21:31", by: book)
        #expect(draft.form.line == "once 2026-12-31 21:31")
        draft.take(at: "21:30", by: book)
        #expect(draft.form.line == "once 2027-01-01 21:30")
        draft.form.date = "2027-01-05"
        draft.take(at: "22:00", by: book)
        #expect(draft.form.line == "once 2027-01-05 22:00")
        // One that was left until its day had gone by.
        draft.form.date = "2026-12-24"
        draft.take(at: "22:30", by: book)
        #expect(draft.form.line == "once 2026-12-31 22:30")
        // As it began again, nothing in it is asked about.
        draft.take(at: "09:00", by: book)
        draft.take(.weekdays, by: book)
        #expect(!draft.changed)
    }

    /// A task that runs once already keeps its day, also through another
    /// choice of how often.
    @Test func aTaskThatRunsOnceKeepsItsDay() async throws {
        let once = #""on":true,"shape":{"kind":"once","date":"2027-02-03","at":"18:00"}"#
        let there = try list(task("t1", "Nightly", once))
        let book = TaskBook()
        await book.read { _ in .success(there) }
        let seen = try #require(book.task("t1"))
        let draft = TaskDraft(store: store())
        draft.begin(on: UUID(), form: TaskForm(seen, today: book.today), editing: seen)
        #expect(draft.form.line == "once 2027-02-03 18:00")
        draft.take(.daily, by: book)
        draft.take(.once, by: book)
        #expect(draft.form.line == "once 2027-02-03 18:00" && !draft.changed)
        draft.take(at: "19:00", by: book)
        #expect(draft.form.line == "once 2027-02-03 19:00")
    }

    /// A press while the form is on its way sends nothing more, and what is
    /// written stays until the computer has it.
    @Test func aNewTaskIsMadeOnce() async throws {
        let empty = try list()
        let made = try list(task("t9", "Report"))
        let answer = try told(#"{"version":1,"task":{"id":"t9"}}"#)
        let mac = AskedComputer { $0[1] == "add" ? .success(answer) : .success(empty) }
        let store = store()
        let draft = TaskDraft(store: store)
        let book = TaskBook()
        draft.begin(on: UUID(), form: form(""))
        draft.form.name = "Report"
        mac.holds = { $0[1] == "add" }
        async let first = draft.send(book, mac.ask)
        await mac.held(1)
        #expect(draft.sending)
        #expect(await draft.send(book, mac.ask) == nil)
        #expect(TaskDraft(store: store).resume { _ in true })
        mac.answers = { _ in .success(made) }
        mac.letGo()
        #expect(await first == "t9")
        #expect(mac.count("tasks add") == 1 && !draft.changed && store.data(forKey: "task-draft") == nil)
    }

    /// One whose answer was lost was made all the same: a further press, in
    /// this app or the next, finds it, and what was changed since goes to it.
    @Test func aTaskWhoseAnswerWasLostIsNotMadeTwice() async throws {
        let empty = try list(task("t1", "Report"))
        let made = try list(task("t1", "Report"), task("t9", "Report"))
        let mac = AskedComputer { $0[1] == "add" ? .failure(.silence) : .success(empty) }
        let store = store()
        let draft = TaskDraft(store: store)
        let book = TaskBook()
        draft.begin(on: UUID(), form: form("Report", ""))
        draft.form.words = "Run the tests"
        // Neither the answer nor the list after it came.
        await book.read(mac.ask)
        mac.answers = { _ in .failure(.silence) }
        #expect(await draft.send(book, mac.ask) == nil)
        #expect(draft.refused != nil && draft.changed)

        // The app was ended and began again: the task of that name that was
        // there before is not taken for it.
        let next = TaskDraft(store: store)
        let fresh = TaskBook()
        #expect(next.resume { $0.editing == nil })
        mac.answers = { _ in .success(made) }
        #expect(await next.send(fresh, mac.ask) == "t9")
        #expect(mac.count("tasks add") == 1 && mac.count("tasks edit") == 1)
        #expect(mac.asked.last { $0[1] == "edit" }?[2] == "t9")
    }

    /// The answer to one form is not another's, begun meanwhile; the one it
    /// is of comes back with why it was refused.
    @Test func aLateAnswerLeavesTheFormBegunMeanwhile() async throws {
        let empty = try list(task("t1"))
        let mac = AskedComputer { $0[1] == "add" ? .failure(Refusal("Give the task a name.")) : .success(empty) }
        let draft = TaskDraft(store: store())
        let book = TaskBook()
        await book.read(mac.ask)
        draft.begin(on: UUID(), form: form(""))
        draft.form.name = "First"
        mac.holds = { $0[1] == "add" }
        async let first = draft.send(book, mac.ask)
        await mac.held(1)
        draft.begin(on: UUID(), form: form(""))
        draft.form.name = "Second"
        mac.letGo()
        #expect(await first == nil)
        #expect(draft.refused == nil && draft.form.name == "Second" && !draft.sending)
        #expect(draft.resume { $0.form.name == "First" } && draft.refused != nil)
    }

    /// One that is left while it is on its way is made once: opened again it
    /// is still on its way, and it is gone once it is made.
    @Test func aFormLeftOnItsWayIsMadeOnce() async throws {
        let empty = try list(task("t1"))
        let answer = try told(#"{"version":1,"task":{"id":"t9"}}"#)
        let mac = AskedComputer { $0[1] == "add" ? .success(answer) : .success(empty) }
        let draft = TaskDraft(store: store())
        let book = TaskBook()
        await book.read(mac.ask)
        draft.begin(on: UUID(), form: form(""))
        draft.form.name = "First"
        mac.holds = { $0[1] == "add" }
        async let first = draft.send(book, mac.ask)
        await mac.held(1)
        #expect(draft.resume { $0.editing == nil } && draft.form.name == "First" && draft.sending && !draft.back)
        #expect(await draft.send(book, mac.ask) == nil)
        draft.begin(on: UUID(), form: form(""))
        draft.form.name = "Second"
        mac.letGo()
        #expect(await first == "t9" && mac.count("tasks add") == 1)
        #expect(draft.form.name == "Second" && draft.changed && !draft.sending)
        #expect(!draft.resume { $0.form.name == "First" })
    }

    /// A task changed elsewhere is shown as it is now, with what was written
    /// here kept; the next press names what it is now.
    @Test func anEditOfATaskChangedElsewhereKeepsWhatWasWritten() async throws {
        let seen = try #require(ScheduledTasks(list(task("t1")))?.tasks.first)
        let now = try list(
            #"{"id":"t1","name":"Nightly","words":"Run the linter","place":{"kind":"new","folder":"/w/orbit"},"edited":"aa11","on":true}"#
        )
        let mac = AskedComputer {
            $0[1] == "edit"
                ? .failure(Refusal("Changed elsewhere: the form shows the task as it is now.")) : .success(now)
        }
        let draft = TaskDraft(store: store())
        let book = TaskBook()
        draft.begin(on: UUID(), form: TaskForm(seen, today: "2026-12-20"), editing: seen)
        draft.form.name = "Every night"
        #expect(await draft.send(book, mac.ask) == nil)
        #expect(draft.form.words == "Run the linter" && draft.form.name == "Every night" && draft.refused != nil)
        mac.answers = { $0[1] == "edit" ? .success(.object([:])) : .success(now) }
        #expect(await draft.send(book, mac.ask) == "t1")
        #expect(
            mac.asked.last { $0[1] == "edit" }?.starts(with: ["tasks", "edit", "t1", "--edited", "aa11", "--name"])
                == true)
    }

    // MARK: Its words

    /// Times are said without how far away they are, on the computer's
    /// calendar and in the app's language, as they were told or not.
    @Test func aTimeIsSaidAsTheComputersClockReadsIt() throws {
        // 21 December 2026, 22:30 UTC: at +03:00 it is the day after.
        let now = 1_797_892_200.0
        let zone = 3 * 3600
        func at(_ words: String) -> String { TaskTime.said(words, now: now, zone: zone) }
        #expect(at("Today at 09:00 (in 7 hours)") == String(localized: "Today at \("09:00")"))
        #expect(at("Tomorrow at 09:00 (in 31 hours)") == String(localized: "Tomorrow at \("09:00")"))
        #expect(at("Yesterday at 23:30") == String(localized: "Yesterday at \("23:30")"))
        #expect(!at("On Thursday at 09:00 (in 2 days)").contains("("))
        // Words of another form stay as they came.
        #expect(at("When the moon is full") == "When the moon is full")
    }

    /// Whose clock it is, where it shows another hour than the phone's.
    @Test func anotherClockIsNamed() throws {
        #expect(TaskTime.apart(3600, name: "Studio", phone: 3600) == nil)
        let ahead = try #require(TaskTime.apart(4 * 3600, name: "Studio", phone: 0))
        let behind = try #require(TaskTime.apart(-5400, name: "Studio", phone: 0))
        #expect(ahead != behind && ahead.contains("Studio") && ahead.contains("4") && behind.contains("30"))
    }

    /// The line under a task's name says what is true of it now.
    @Test func theSecondLineSaysWhatIsTrueNow() throws {
        func read(_ rest: String) throws -> ScheduledTask {
            try #require(ScheduledTasks(list(task("t1", "Nightly", rest)))?.tasks.first)
        }
        func said(_ rest: String, on: Bool = true) throws -> String {
            TaskWords.second(try read(rest), on: on, of: "orbit", now: 1_797_000_000, zone: 0)
        }
        let when = #""whenWords":"Every day at 09:00""#
        #expect(try said(#""on":true,"next":1797100000,"# + when).hasSuffix(" · orbit"))
        #expect(
            try said(#""on":true,"next":1797100000,"running":true,"# + when) == String(localized: "Running now")
                + " · orbit")
        #expect(
            try said(#""on":true,"running":true,"last":{"run":"r1","end":"asking"},"# + when)
                == String(localized: "Waiting for you") + " · orbit")
        // On, and no run is to come: its schedule is over.
        #expect(try said(#""on":true,"# + when) == String(localized: "No more runs") + " · orbit")
        // Off, when it would run stands there.
        #expect(try !said(#""on":false,"# + when, on: false).contains(String(localized: "No more runs")))
        #expect(TaskWords.added(by: "A program in Terminal 3") != TaskWords.added(by: "Codex in Terminal 3"))
    }

    /// What a run's conversation may do is said by this phone's word for it,
    /// as the form and the task's page say it.
    @Test func aRunsModeIsCalledAsItsTasksIs() throws {
        let met = #""on":true,"last":{"run":"r1","end":"done","met":"Ask Before Edits, Opus 5.5"}"#
        let run = try #require(ScheduledTasks(list(task("t1", "Nightly", met)))?.tasks.first?.last)
        let names = String(localized: "Ask Before Edits") + ", Opus 5.5"
        #expect(TaskWords.about(run) == String(localized: "Ran with \(names)"))
    }

    /// A run says what its agent said last, and one that did not end well
    /// first why.
    @Test func aRunSaysWhatItsAgentSaidLast() throws {
        func read(_ rest: String) throws -> TaskRun {
            let last = #""on":true,"last":{"run":"r1",\#(rest)}"#
            return try #require(ScheduledTasks(list(task("t1", "Nightly", last)))?.tasks.first?.last)
        }
        let done = try read(
            ##""end":"done","answer":"# Nightly\n\n**All green.**\n\nNothing to fix in `core`.","files":2"##)
        #expect(
            TaskWords.lines(done).map(\.words) == [
                "Nightly All green. Nothing to fix in core.", String(localized: "\(2) files changed"),
            ])
        let failed = try read(#""end":"failed","why":"Stopped by you.","answer":"The server did not answer.""#)
        #expect(TaskWords.lines(failed).map(\.about) == [true, false])
        #expect(TaskWords.lines(failed).last?.words == "The server did not answer.")
        // One of a computer that keeps no answer says what it said before.
        let older = try read(#""end":"done","how":"now""#)
        #expect(TaskWords.lines(older).map(\.words) == [String(localized: "Run Now")])
    }

    @Test(arguments: [
        ("- Fixed the tests\n- Wrote the [notes](https://a.example/n)", "Fixed the tests · Wrote the notes"),
        ("> Quoted\n\n```sh\ncargo test\n```\nIt *passes*.", "Quoted cargo test It passes."),
        ("| A | B |\n|---|---|\n| 1 | 2 |", "A · B · 1 · 2"),
        ("", ""),
    ])
    func anAnswerIsSaidInOneLineWithoutItsMarks(answer: String, line: String) {
        #expect(ChatMarkdown.line(answer) == line)
    }

    /// A long one is read no further than a row has room for, and its last
    /// word's mark is not left open.
    @Test func aLongAnswersLineEndsWithNoOpenMark() {
        let line = ChatMarkdown.line(String(repeating: "word ", count: 75) + "**bold words that go on** and on")
        #expect(line.hasPrefix("word word") && !line.contains("*") && line.count < 384)
    }
}
