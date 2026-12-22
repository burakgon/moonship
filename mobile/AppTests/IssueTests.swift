import MoonshipBridge
import SwiftUI
import Testing

@testable import Moonship

@MainActor @Suite struct IssueTests {
    private let project = IssueProject(computer: UUID(), root: "/w/orbit")

    private func issue(
        _ number: Int, _ title: String = "", state: String = "open", labels: [String] = [], author: String = "dana"
    )
        -> String
    {
        let marks = labels.map { #"{"name":"\#($0)","color":"d73a4a"}"# }.joined(separator: ",")
        return
            #"{"number":\#(number),"title":"\#(title.isEmpty ? "Issue \(number)" : title)","state":"\#(state)","author":"\#(author)","created":1797000000,"labels":[\#(marks)],"assignees":[],"comments":0}"#
    }
    private func page(_ issues: [String], count: Int = 0, cursor: String = "") throws -> ChatValue {
        try told(
            #"{"version":1,"repo":"team/orbit","viewer":"mira","count":\#(count),"cursor":"\#(cursor)","issues":[\#(issues.joined(separator: ","))],"labels":[{"name":"bug","color":"d73a4a"}]}"#
        )
    }
    private func whole(
        _ number: Int, state: String = "open", labels: [String] = [], comments: [(String, String, Double)] = [],
        assignees: String = ""
    ) throws -> ChatValue {
        let marks = labels.map { #"{"name":"\#($0)","color":"d73a4a"}"# }.joined(separator: ",")
        let said = comments.map { #"{"author":"\#($0.0)","body":"\#($0.1)","created":\#($0.2)}"# }.joined(
            separator: ",")
        return try told(
            #"{"version":1,"viewer":"mira","issue":{"number":\#(number),"title":"Issue \#(number)","state":"\#(state)","author":"dana","created":1797000000,"labels":[\#(marks)],"assignees":[\#(assignees)],"earlier":0,"comments":[\#(said)]},"labels":[{"name":"bug","color":"d73a4a"}]}"#
        )
    }
    private func store() -> UserDefaults { UserDefaults(suiteName: "issue-tests-" + UUID().uuidString)! }
    private var now: Double { Date.now.timeIntervalSince1970 }

    // MARK: The list

    @Test func theFilterIsAskedAsTheComputerReadsIt() {
        var filter = IssueFilter()
        #expect(filter.asks("/w") == ["issues", "list", "/w", "--state", "open"] && !filter.narrow && !filter.chosen)
        filter = IssueFilter(state: "all", who: "mine", label: "good first issue", search: "safari")
        #expect(
            filter.asks("/w", after: "abc") == [
                "issues", "list", "/w", "--state", "all", "--mine", "--label", "good first issue", "--search", "safari",
                "--after", "abc",
            ])
        #expect(filter.narrow && filter.chosen)
        // Its menu's sign tells of what was chosen there: what is searched
        // for stands in a field of its own, and those closed are no fewer.
        #expect(IssueFilter(search: "safari").narrow && !IssueFilter(search: "safari").chosen)
        #expect(!IssueFilter(state: "closed").narrow && IssueFilter(state: "closed").chosen)
    }

    /// The answer to a filter chosen before does not stand under the one
    /// chosen now.
    @Test func aLateListDoesNotStandUnderAnotherFilter() async throws {
        let open = try page([issue(1)])
        let closed = try page([issue(2, state: "closed")])
        let mac = AskedComputer { $0.contains("closed") ? .success(closed) : .success(open) }
        mac.holds = { _ in true }
        let book = IssueBook(root: "/w/orbit")
        async let first: Void = book.read(IssueFilter(), mac.ask)
        await mac.held(1)
        async let second: Void = book.read(IssueFilter(state: "closed"), mac.ask)
        await mac.held(2)
        mac.letGo(1)
        await second
        mac.letGo()
        await first
        #expect(book.listing?.issues.map(\.number) == [2] && book.filter.state == "closed")
    }

    /// Hundreds come a page at a time, each issue once, however the list
    /// moved meanwhile; read anew, what was loaded stays.
    @Test func hundredsComeAPageAtATime() async throws {
        let first = try page([issue(9), issue(8), issue(7)], count: 6, cursor: "p2")
        let second = try page([issue(7), issue(6), issue(5)], count: 6, cursor: "p3")
        let mac = AskedComputer { $0.contains("p2") ? .success(second) : .success(first) }
        let book = IssueBook(root: "/w/orbit")
        await book.read(IssueFilter(), mac.ask)
        #expect(book.listing?.count == 6 && book.listing?.cursor == "p2")
        #expect(await book.more(mac.ask) == nil)
        #expect(book.listing?.issues.map(\.number) == [9, 8, 7, 6, 5] && book.listing?.cursor == "p3")

        // One new on top, and 8 closed elsewhere since.
        let anew = try page([issue(10), issue(9), issue(7)], count: 6, cursor: "p2")
        mac.answers = { _ in .success(anew) }
        await book.read(IssueFilter(), mac.ask)
        #expect(book.listing?.issues.map(\.number) == [10, 9, 7, 6, 5] && book.listing?.cursor == "p3")
        // Asked for all of it again, it begins again.
        await book.read(IssueFilter(), whole: true, mac.ask)
        #expect(book.listing?.issues.map(\.number) == [10, 9, 7] && book.listing?.cursor == "p2")

        // A page that does not come says so, and leaves the way to ask again.
        mac.answers = { _ in .failure(.silence) }
        #expect(await book.more(mac.ask) != nil && book.listing?.cursor == "p2" && !book.turning)
    }

    /// A list that did not come leaves the rows of the same filter, and
    /// none under another.
    @Test func aListThatDoesNotComeLeavesItsOwnRows() async throws {
        let open = try page([issue(1)])
        let mac = AskedComputer { _ in .success(open) }
        let book = IssueBook(root: "/w/orbit")
        await book.read(IssueFilter(), mac.ask)
        mac.answers = { _ in .failure(.silence) }
        await book.read(IssueFilter(), mac.ask)
        #expect(book.listing?.issues.count == 1 && book.refusal == .silence)
        await book.read(IssueFilter(state: "closed"), mac.ask)
        #expect(book.listing == nil && book.refusal == .silence)
    }

    // MARK: One issue

    /// Each issue's answer is its own, and an older one of the same issue
    /// does not replace what was read since.
    @Test func aLateIssueIsNotShownForAnother() async throws {
        let open = try whole(1)
        let closed = try whole(1, state: "closed")
        let other = try whole(2)
        let mac = AskedComputer { $0.last == "2" ? .success(other) : .success(open) }
        mac.holds = { _ in true }
        let book = IssueBook(root: "/w/orbit")
        async let first = book.look(1, mac.ask)
        await mac.held(1)
        async let second = book.look(2, mac.ask)
        await mac.held(2)
        mac.answers = { _ in .success(closed) }
        async let third = book.look(1, mac.ask)
        await mac.held(3)
        mac.letGo(2)
        _ = await third
        mac.letGo(1)
        _ = await second
        mac.letGo()
        _ = await first
        #expect(book.reads[1]?.view.issue.open == false && book.reads[2]?.view.issue.number == 2)
    }

    /// What was done to an issue shows in its row at once: closed, it leaves
    /// the open ones, though GitHub's search still finds it for a moment.
    @Test func whatWasDoneShowsInTheList() async throws {
        let list = try page([issue(2), issue(1, labels: ["bug"])], count: 2)
        let lagging = try page([issue(2), issue(1, state: "closed", labels: ["bug"])], count: 2)
        let closed = try whole(1, state: "closed", labels: ["bug"])
        let mac = AskedComputer { $0[1] == "list" ? .success(list) : .success(closed) }
        let book = IssueBook(root: "/w/orbit")
        await book.read(IssueFilter(), mac.ask)
        #expect(await book.act(.close(planned: true), on: 1, mac.ask) == nil)
        #expect(book.listing?.issues.map(\.number) == [2] && book.listing?.count == 1)
        mac.answers = { _ in .success(lagging) }
        await book.read(IssueFilter(), mac.ask)
        #expect(book.listing?.issues.map(\.number) == [2])
    }

    /// Two labels pressed one after the other are both changed, in the order
    /// they were pressed, and show at once.
    @Test func noPressIsLostWhileOneIsOnItsWay() async throws {
        let done = try whole(1, labels: ["bug", "ui"])
        let mac = AskedComputer { _ in .success(done) }
        mac.holds = { $0[1] == "label" }
        let book = IssueBook(root: "/w/orbit")
        await book.look(1, mac.ask)
        let before = try #require(IssueView(whole(1))?.issue)
        async let first = book.act(.label("bug", true), on: 1, mac.ask)
        await mac.held(1)
        async let second = book.act(.label("ui", true), on: 1, mac.ask)
        while book.wishes[1]?.count != 2 { await Task.yield() }
        #expect(book.has("bug", before) && book.has("ui", before))
        #expect(mac.count("issues label") == 1)
        mac.letGo()
        await mac.held(1)
        mac.letGo()
        #expect(await first == nil)
        #expect(await second == nil)
        #expect(
            mac.asked.filter { $0[1] == "label" }.map { $0[4] } == ["bug", "ui"] && book.wishes[1]?.isEmpty == true)
    }

    @Test func anActWhoseAnswerWasLostIsLookedAt() async throws {
        let closed = try whole(1, state: "closed")
        let open = try whole(1)
        let mac = AskedComputer { $0[1] == "close" ? .failure(.silence) : .success(closed) }
        let book = IssueBook(root: "/w/orbit")
        #expect(await book.act(.close(planned: false), on: 1, mac.ask) == nil)
        #expect(mac.asked[0] == ["issues", "close", "/w/orbit", "1", "not-planned"])
        mac.answers = { $0[1] == "close" ? .failure(.silence) : .success(open) }
        #expect(await book.act(.close(planned: true), on: 1, mac.ask) == .silence)
    }

    // MARK: Words being written

    /// A new issue's words are there after its sheet, and after the app.
    @Test func aNewIssuesWordsAreKept() {
        let store = store()
        let writing = IssueWriting(store: store)
        writing.begin(in: project)
        #expect(!writing.changed && store.data(forKey: "issue-words") == nil)
        writing.form?.title = "Crash"
        writing.sheet = nil
        let next = IssueWriting(store: store)
        next.begin(in: IssueProject(computer: project.computer, root: "/w/atlas"))
        #expect(next.form?.title == "Crash" && next.form?.project == project)
        next.discard()
        next.begin(in: project)
        #expect(next.form?.title.isEmpty == true)
    }

    /// Changes to a program's draft are its own, and Cancel gives the draft
    /// back as the program wrote it.
    @Test func aDraftsEditsAreItsOwn() throws {
        let drafts = IssueDraft.list(
            try told(
                #"{"version":1,"drafts":[{"id":"d1","root":"/w/orbit","title":"One","body":"1","by":"Codex in Terminal 3"},{"id":"d2","root":"/w/orbit","title":"Two","body":"2","by":"A program in Terminal 4"}]}"#
            ))
        let writing = IssueWriting(store: store())
        writing.open(drafts[0], in: project)
        writing.form?.title = "One, changed"
        writing.open(drafts[1], in: project)
        #expect(writing.form?.title == "Two" && !writing.changed)
        writing.open(drafts[0], in: project)
        #expect(writing.form?.title == "One, changed" && writing.changed)
        writing.discard()
        writing.open(drafts[0], in: project)
        #expect(writing.form?.title == "One")
        #expect(IssueWords.drafted(by: drafts[0].by) != IssueWords.drafted(by: drafts[1].by))
    }

    @Test func aNewIssueIsMadeOnce() async throws {
        let answer = try told(#"{"version":1,"number":142,"url":"https://github.com/a/b/issues/142"}"#)
        let mac = AskedComputer { _ in .success(answer) }
        let writing = IssueWriting(store: store())
        writing.begin(in: project)
        #expect(await writing.make(mac.ask) == nil && writing.refused != nil && mac.asked.isEmpty)
        writing.form?.title = " Crash "
        writing.form?.words = "It crashes."
        writing.form?.label = "bug"
        mac.holds = { _ in true }
        async let first = writing.make(mac.ask)
        await mac.held(1)
        #expect(writing.sending)
        #expect(await writing.make(mac.ask) == nil)
        mac.letGo()
        #expect(await first == 142)
        #expect(mac.asked == [["issues", "new", "/w/orbit", "Crash", "It crashes.", "--label", "bug"]])
        #expect(writing.sheet == nil && !writing.changed)
    }

    /// One whose answer was lost is looked for before it is sent again: the
    /// one that is there is taken, with what was changed since.
    @Test func anIssueWhoseAnswerWasLostIsNotMadeTwice() async throws {
        let store = store()
        let writing = IssueWriting(store: store)
        let mac = AskedComputer { _ in .failure(.silence) }
        writing.begin(in: project)
        writing.form?.title = "Crash"
        #expect(await writing.make(mac.ask) == nil && writing.refused != nil && writing.changed)

        // Another of that title, of long ago, is not it.
        let old = issue(3, "Crash", author: "mira").replacingOccurrences(of: "1797000000", with: "1700000000")
        let made = issue(142, "Crash", author: "mira").replacingOccurrences(of: "1797000000", with: String(Int(now)))
        let list = try page([made, old])
        mac.answers = { _ in .success(list) }
        let next = IssueWriting(store: store)
        next.begin(in: project)
        next.form?.words = "It crashes on start."
        #expect(await next.make(mac.ask) == 142)
        #expect(mac.count("issues new") == 1)
        #expect(mac.asked.last == ["issues", "edit", "/w/orbit", "142", "Crash", "It crashes on start."])

        // Not there: it goes out again.
        let only = try page([old])
        let answer = try told(#"{"version":1,"number":143}"#)
        next.begin(in: project)
        next.form?.title = "Crash"
        mac.answers = { _ in .failure(.silence) }
        #expect(await next.make(mac.ask) == nil)
        mac.answers = { $0[1] == "list" ? .success(only) : .success(answer) }
        #expect(await next.make(mac.ask) == 143)
        #expect(mac.count("issues new") == 3)
    }

    /// One that may be in a project already does not go to another too.
    @Test func anIssueWhoseAnswerWasLostStaysWithItsProject() async throws {
        let other = IssueProject(computer: project.computer, root: "/w/atlas")
        let mac = AskedComputer { _ in .failure(.silence) }
        let writing = IssueWriting(store: store())
        writing.begin(in: project)
        writing.form?.title = "Crash"
        writing.form?.label = "bug"
        writing.move(to: other)
        #expect(writing.form?.project == other && writing.form?.label == nil)
        writing.move(to: project)
        #expect(await writing.make(mac.ask) == nil && !writing.movable)
        writing.move(to: other)
        #expect(writing.form?.project == project)
        // Refused, it is nowhere, and is free again.
        let none = try page([])
        mac.answers = { $0[1] == "list" ? .success(none) : .failure(Refusal("No.")) }
        #expect(await writing.make(mac.ask) == nil && writing.movable)
    }

    /// A sent draft is gone from the list at once, and its computer is told
    /// until it knows.
    @Test func aSentDraftIsNotOfferedAgain() async throws {
        let drafts = try told(
            #"{"version":1,"drafts":[{"id":"d1","root":"/w/orbit","title":"One","body":"1","by":"Codex in Terminal 3"}]}"#
        )
        let draft = try #require(IssueDraft.list(drafts).first)
        let answer = try told(#"{"version":1,"number":5}"#)
        let store = store()
        let writing = IssueWriting(store: store)
        let mac = AskedComputer { $0[1] == "drop-draft" ? .failure(.silence) : .success(answer) }
        writing.open(draft, in: project)
        #expect(await writing.make(mac.ask) == 5 && writing.dropped(draft))
        await writing.sweep(project.computer, mac.ask)
        #expect(writing.dropped(draft))
        // The app was ended meanwhile.
        let next = IssueWriting(store: store)
        #expect(next.dropped(draft))
        mac.answers = { _ in .success(answer) }
        await next.sweep(UUID(), mac.ask)
        #expect(next.dropped(draft))
        await next.sweep(project.computer, mac.ask)
        #expect(!next.dropped(draft) && mac.asked.last == ["issues", "drop-draft", "d1"])
    }

    /// An answer is said in the sheet it was asked from, and an issue on its
    /// way is the one that went, whatever is opened meanwhile.
    @Test func anAnswerBelongsToWhatItWasAskedFor() async throws {
        let drafts = try told(
            #"{"version":1,"drafts":[{"id":"d1","root":"/w/orbit","title":"One","body":"1","by":"Codex in Terminal 3"}]}"#
        )
        let draft = try #require(IssueDraft.list(drafts).first)
        let answer = try told(#"{"version":1,"number":5}"#)
        let at = IssueAt(project: project, number: 1)
        let writing = IssueWriting(store: store())
        let book = IssueBook(root: "/w/orbit")
        let mac = AskedComputer { _ in .failure(Refusal("No.")) }
        mac.holds = { _ in true }
        writing.openComment(on: at)
        writing.write("Same here.", on: at)
        async let said = writing.send(on: at, book, mac.ask)
        await mac.held(1)
        writing.begin(in: project)
        mac.letGo()
        #expect(await said == false)
        #expect(writing.sheet == .issue && writing.refused == nil)
        writing.openComment(on: at)
        #expect(writing.refused != nil && writing.comment(on: at) == "Same here.")

        writing.begin(in: project)
        writing.form?.title = "Crash"
        mac.answers = { _ in .success(answer) }
        async let first = writing.make(mac.ask)
        await mac.held(1)
        writing.open(draft, in: project)
        #expect(writing.draft == nil && writing.form?.title == "Crash")
        writing.openComment(on: at)
        mac.letGo()
        #expect(await first == 5)
        #expect(writing.sheet == .comment(at) && !writing.dropped(draft))
        writing.open(draft, in: project)
        #expect(writing.form?.title == "One")
    }

    /// Each issue's comment is its own; sent, only its own words go.
    @Test func aCommentIsKeptWithItsIssueAndSentOnce() async throws {
        let one = IssueAt(project: project, number: 1)
        let two = IssueAt(project: project, number: 2)
        let store = store()
        let writing = IssueWriting(store: store)
        let book = IssueBook(root: "/w/orbit")
        writing.write("On one", on: one)
        writing.write("On two", on: two)
        #expect(IssueWriting(store: store).comment(on: one) == "On one")
        let view = try whole(1)
        let mac = AskedComputer { _ in .success(view) }
        mac.holds = { $0[1] == "comment" }
        async let first = writing.send(on: one, book, mac.ask)
        await mac.held(1)
        #expect(await writing.send(on: one, book, mac.ask) == false)
        mac.letGo()
        #expect(await first)
        #expect(mac.asked[0] == ["issues", "comment", "/w/orbit", "1", "On one"] && mac.count("issues comment") == 1)
        #expect(writing.comment(on: one).isEmpty && writing.comment(on: two) == "On two")
    }

    /// A comment whose answer was lost is looked for: there, it is done;
    /// not there, it goes out again.
    @Test func aCommentWhoseAnswerWasLostIsNotSaidTwice() async throws {
        let at = IssueAt(project: project, number: 1)
        let store = store()
        let writing = IssueWriting(store: store)
        let book = IssueBook(root: "/w/orbit")
        let mac = AskedComputer { _ in .failure(.silence) }
        writing.openComment(on: at)
        writing.write("Same here.", on: at)
        #expect(await writing.send(on: at, book, mac.ask) == false)
        #expect(writing.refused != nil && writing.comment(on: at) == "Same here.")

        // Someone else said the same: that is not it.
        let others = try whole(1, comments: [("dana", "Same here.", now)])
        mac.answers = { $0[1] == "comment" ? .failure(.silence) : .success(others) }
        #expect(await writing.send(on: at, book, mac.ask) == false)
        #expect(mac.count("issues comment") == 2)
        let there = try whole(1, comments: [("dana", "Same here.", now), ("mira", "Same here.", now)])
        mac.answers = { _ in .success(there) }
        #expect(await writing.send(on: at, book, mac.ask))
        #expect(mac.count("issues comment") == 2 && writing.comment(on: at).isEmpty)

        // The page that is read later finds it too.
        writing.write("Same here.", on: at)
        mac.answers = { _ in .failure(.silence) }
        _ = await writing.send(on: at, book, mac.ask)
        writing.settle(try #require(IssueView(there)), of: at)
        #expect(writing.comment(on: at).isEmpty)
        // Words not sent yet are left alone, though they are there already.
        writing.write("Same here.", on: at)
        writing.settle(try #require(IssueView(there)), of: at)
        #expect(writing.comment(on: at) == "Same here.")
    }

    // MARK: Which project

    /// The one chosen stays; before one is chosen, the one in front, and one
    /// that is not on GitHub is passed over.
    @Test func theProjectThatShowsIsTheOneChosen() {
        let mac = UUID()
        let other = UUID()
        func of(_ name: String, _ computer: UUID? = nil) -> IssueProject {
            IssueProject(computer: computer ?? mac, root: "/w/" + name)
        }
        let store = store()
        let place = IssuesPlace(store: store)
        let all = [of("orbit"), of("atlas"), of("notes")]
        place.settle(among: all, front: of("atlas")) { _ in true }
        #expect(place.project == of("atlas") && !place.picked)
        // The workspace in front changes: the list does not.
        place.settle(among: all, front: of("notes")) { _ in true }
        #expect(place.project == of("atlas"))
        place.leave(of("atlas"))
        place.settle(among: all, front: of("atlas")) { _ in true }
        #expect(place.project == of("orbit"))
        // None is on GitHub: the first is shown, and says so.
        place.leave(of("orbit"))
        place.leave(of("notes"))
        place.settle(among: all, front: nil) { _ in true }
        #expect(place.project == of("orbit"))

        place.filter.label = "bug"
        place.chosen = IssueAt(project: of("orbit"), number: 3)
        place.show(of("notes"))
        #expect(place.filter.label == nil && place.chosen == nil && place.picked)
        // Chosen, it stays through the end of the app, and while its computer
        // is away; not once it is gone.
        let next = IssuesPlace(store: store)
        next.settle(among: [of("orbit", other)], front: nil) { $0 != mac }
        #expect(next.project == of("notes"))
        next.settle(among: [of("orbit", other)], front: nil) { _ in true }
        #expect(next.project == of("orbit", other) && !next.picked)
    }

    @Test func aRowSaysWhoseItIsOrWhoIsAtIt() throws {
        let row = try #require(IssueListing(page([issue(41, labels: ["bug"])]))?.issues.first)
        let day = 1_797_000_000.0 + 3 * 86_400
        let plain = IssueWords.second(row, work: nil, now: day)
        #expect(plain.hasPrefix("#41 · dana · ") && plain.contains("3"))
        #expect(!plain.contains("\u{202F}"))
        let work = IssueWork(
            row: Projects.Row(workspace: nil, folder: "/w", terminals: []), agent: "Codex", state: .working)
        #expect(IssueWords.second(row, work: work, now: day) == "#41 · " + String(localized: "\("Codex") is working"))
        var rest = work
        rest.state = nil
        #expect(IssueWords.second(row, work: rest, now: day).hasSuffix(String(localized: "has a workspace")))
    }

    /// What just fits on a line stands on it: an issue's label fell from its
    /// line over the next one, where its measured width came out a hair
    /// under the sum it was placed by.
    @Test func aLabelThatJustFitsStaysOnItsLine() throws {
        let inks = [Color.red, .green, .blue]
        for thirds in [[60, 47, 27], [67, 40, 34], [60, 117, 41]] {
            let widths = thirds.map { CGFloat($0) / 3 }
            let flow = ChipFlow(spacing: 8) {
                ForEach(0..<3, id: \.self) { inks[$0].frame(width: widths[$0], height: 10) }
            }
            let image = try #require(ImageRenderer(content: flow).cgImage)
            let middle = CGRect(x: widths[0] + widths[1] + 16 + widths[2] / 2, y: 5, width: 1, height: 1)
            let last = try #require(image.cropping(to: middle))
            var ink = [UInt8](repeating: 0, count: 4)
            let context = CGContext(
                data: &ink, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
                space: CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            try #require(context).draw(last, in: CGRect(x: 0, y: 0, width: 1, height: 1))
            #expect(image.height == 10 && ink[2] > 128 && ink[3] == 255, "\(thirds)")
        }
    }
}
