import Foundation
import Testing

@testable import MoonshipBridge

private func line(_ json: String) -> [String: ChatValue] {
    ChatValue(try! JSONSerialization.jsonObject(with: Data(json.utf8))).object ?? [:]
}

/// What 0.29 tells the phones, read with rubbish, missing and unknown
/// members: none of it breaks what a computer of before tells.
@MainActor @Suite struct Readers029 {
    /// A Sidebar of two Terminals, 7 and 9, as a computer of 0.26 to 0.28
    /// writes it: since, the clock, no profiles, and the awake flag.
    private func head(awake: UInt32 = 1) -> Writer {
        var w = Writer()
        w.tag(13, 2, 0, 7, 0, 9, 0, 0, 0, 8)
        w.u64(17)
        w.u64(32)
        w.u32(0)
        w.u32(0)
        w.u32(1)
        w.u32(7)
        w.u64(5000)
        w.u64(5060)
        w.u32(0)
        w.u32(awake)
        return w
    }

    private func sidebar(_ w: Writer) throws -> Sidebar {
        guard case .sidebar(let layout) = try Reply.decode(w.data) else { throw BridgeFailure.malformed }
        return layout
    }

    private let workspace = "0123456789abcdef0123456789abcdef"

    /// The list's part after the awake flag, as `Sidebar::write` puts it;
    /// `plans`, where given, between the unread count and the flag that
    /// closes it, as a Core with plans' stops writes them.
    private func tail(
        _ w: inout Writer, put: UInt32 = 1, kind: UInt32 = 1,
        plans: [(UInt32, String, UInt64, String)]? = nil
    ) {
        w.u32(2)
        w.u32(7)
        w.string(workspace)
        w.u32(40)
        w.string("not-a-listed-one")
        w.u32(2)
        w.u32(0)
        w.string(workspace)
        w.u32(0)
        w.u64(0)
        w.u64(4000)
        w.u32(0)
        w.u32(kind)
        w.u32(9)
        w.u32(put)
        w.u64(9000)
        w.u64(4100)
        w.u32(1)
        w.u32(1)
        w.string(workspace)
        w.u32(1)
        w.u32(1)
        w.u32(7)
        w.u64(5050)
        w.u64(44)
        w.u32(3)
        if let plans {
            w.u32(UInt32(plans.count))
            for (id, word, until, limit) in plans {
                w.u32(id)
                w.string(word)
                w.u64(until)
                w.string(limit)
            }
        }
        w.u32(0)
    }

    @Test func aSidebarOf029TellsTheMarksTheBellAndTheAwakeFlagAgain() throws {
        // A computer of before: no list, and the awake flag as it was.
        let before = try sidebar(head())
        #expect(before.list == nil && before.awake)
        var w = head()
        tail(&w)
        let now = try sidebar(w)
        let list = try #require(now.list)
        #expect(list.workspaces == [7: workspace])
        #expect(list.marks[.workspace(workspace)] == RowMark(put: .done, at: 4000, why: .person))
        #expect(list.marks[.terminal(9)] == RowMark(put: .snoozed(until: 9000), at: 4100, why: .merged))
        #expect(list.muted == [workspace] && list.touched == [.terminal(7): 5050])
        #expect(list.revision == 44 && list.unread == 3)
        // The flag told again at the end holds.
        #expect(!now.awake && now.ordered == before.ordered && now.since == before.since)
    }

    @Test func aListPartThatCannotBeReadLeavesTheSidebarAsBefore() throws {
        let before = try sidebar(head())
        for (put, kind) in [(UInt32(7), UInt32(1)), (1, 5)] {
            var w = head()
            tail(&w, put: put, kind: kind)
            let read = try sidebar(w)
            #expect(read.list == nil && read.ordered == before.ordered && read.awake)
        }
        var whole = head()
        tail(&whole)
        let size = head().data.count
        // Cut anywhere inside it: the rest stands, the list is none.
        for cut in stride(from: 1, to: whole.data.count - size - 4, by: 3) {
            var torn = Writer()
            torn.data = Data(whole.data.dropLast(cut + 4))
            let read = try sidebar(torn)
            #expect(read.list == nil && read.ordered == before.ordered)
        }
    }

    @Test func aSidebarTellsEachConversationThatWaitsForItsPlanOrNoneAsAComputerOfBeforeDoes() throws {
        // With the field: of a Terminal it lists, in a case this app knows.
        var w = head()
        tail(
            &w,
            plans: [
                (7, "goes-on", 6000, "5-hour limit"), (8, "passed", 0, "not listed"), (9, "a-later-case", 0, "x"),
                (9, "used-up", 0, ""),
            ])
        let told = try sidebar(w)
        let list = try #require(told.list)
        #expect(list.plans == [7: PlanStop(case: .goesOn, until: 6000, limit: "5-hour limit"), 9: PlanStop(case: .usedUp, until: nil, limit: "usage limit")])
        #expect(list.revision == 44 && list.unread == 3 && list.marks.count == 2 && !told.awake)
        // With an empty list, and without the field as a Core of 0.29
        // without plans' stops tells it: none, and the rest as it was.
        for plans in [[], nil] as [[(UInt32, String, UInt64, String)]?] {
            var w = head()
            tail(&w, plans: plans)
            let read = try sidebar(w)
            #expect(read.list?.plans.isEmpty == true && read.list?.unread == 3 && !read.awake)
        }
        // As 0.28 tells it: no list at all.
        #expect(try sidebar(head()).list == nil)
        // A part that does not read: none, and the flag read where it ends
        // the answer.
        for broken in [[(7, String(repeating: "c", count: 65), 1, "x")], [(7, "goes-on", 1, String(repeating: "n", count: 300))]]
            as [[(UInt32, String, UInt64, String)]]
        {
            var w = head()
            tail(&w, plans: broken)
            let read = try sidebar(w)
            #expect(read.list?.plans.isEmpty == true && read.list?.revision == 44 && !read.awake)
        }
        var counted = head()
        tail(&counted, plans: [])
        var torn = Writer()
        torn.data = counted.data.dropLast(8) + Data(little: UInt32(3)) + Data(little: UInt32(1))
        let read = try sidebar(torn)
        #expect(read.list?.plans.isEmpty == true && read.awake)
    }

    @Test func aPlansStopIsReadFromTheChatAsEveryPlaceSaysIt() throws {
        let now: UInt64 = 1_800_000_000
        let told = try #require(PlanStop(state: line(#"{"planStop":{"case":"used-up","until":1800003600000,"limit":"weekly limit"}}"#)))
        #expect(told == PlanStop(case: .usedUp, until: 1_800_003_600, limit: "weekly limit"))
        #expect(told.caseAt(now) == .usedUp && !told.needsYou(now))
        // Once its reset passed it started anew, and needs the person.
        #expect(told.caseAt(now + 3600) == .anew && told.needsYou(now + 3600))
        #expect(PlanStop(case: .usedUp, until: nil, limit: "").needsYou(now))
        #expect(!PlanStop(case: .goesOn, until: 0, limit: "").needsYou(now))
        for word in ["passed", "will-not-terminal", "will-not-conversation"] {
            #expect(PlanStop(case: try #require(PlanStop.Case(rawValue: word)), until: now + 60, limit: "").needsYou(now))
        }
        #expect(PlanStop(state: line(#"{"planStop":{"case":"later"}}"#)) == nil)
        // A chat's program of before: made of what it told.
        let made: [(String, PlanStop.Case, UInt64)] = [
            (#"{"usedUp":{"until":1800003600000},"goOn":{"at":1800003660000}}"#, .goesOn, 1_800_003_660),
            (#"{"usedUp":{"until":1800003600000}}"#, .usedUp, 1_800_003_600),
            (#"{"usedUp":{"until":1800003600000,"passed":true}}"#, .passed, 1_800_003_600),
            (#"{"usedUp":{"missed":"terminal"},"goOn":{"at":1800003660000}}"#, .willNotTerminal, 1_800_003_660),
            (#"{"usedUp":{"missed":"conversation"}}"#, .willNotConversation, 0),
        ]
        for (json, known, until) in made {
            let stop = try #require(PlanStop(state: line(json)), "\(json)")
            #expect(stop.case == known && stop.until == (until == 0 ? nil : until) && stop.limit == "usage limit", "\(json)")
        }
        #expect(PlanStop(state: line(#"{"usedUp":null,"limit":{"until":1}}"#)) == nil)
        // A name is cut at 48 bytes, never inside a letter.
        #expect(PlanStop(case: .usedUp, until: nil, limit: String(repeating: "é", count: 30)).limit.utf8.count == 48)
        #expect(PlanStop(case: .usedUp, until: nil, limit: "a\u{7}b").limit == "usage limit")
        // As the note of a failed turn tells it, by its name or without one.
        let note = PlanStop(failure: .object(line(#"{"kind":"limit","until":1800003600000,"name":"5-hour limit"}"#)))
        #expect(note == PlanStop(case: .usedUp, until: 1_800_003_600, limit: "5-hour limit"))
        #expect(PlanStop(failure: .object(line(#"{"kind":"limit"}"#))) == PlanStop(case: .usedUp, until: nil, limit: PlanStop.unnamed))
        // The bell's kind of it.
        let bell = try #require(ListNotices.reading(#"{"notifications":[{"number":1,"kind":"limit","title":"Claude Code reached its 5-hour limit"}]}"#))
        #expect(bell.notifications.first?.kind == .limit)
    }

    @Test func theListIsAskedByTag130AndNeverPastEightKilobytes() throws {
        var w = Writer()
        w.tag(130, 3)
        for word in ["snooze", "9", "+3600"] { w.string(word) }
        #expect(try Request.list(["snooze", "9", "+3600"]).encode() == Data(little: UInt32(w.data.count)) + w.data)
        #expect(throws: BridgeFailure.overflow) {
            try Request.list(["notify", "done", String(repeating: "x", count: 9000)]).encode()
        }
        #expect(ListAnswer.done(#"{"done":true}"#) == true && ListAnswer.done(#"{"done":false}"#) == false)
        #expect(ListAnswer.done("It asks you. Answer it, or snooze it.") == nil)
    }

    @Test func theBellsListKeepsWhatItCanRead() throws {
        let text = """
            {"version":1,"unread":2,"revision":9,"notifications":[
            {"number":4,"kind":"checks","title":"Checks failed","body":"lint","workspace":"\(workspace)","terminal":7,"link":"https://example.com/pull/1","about":"Orbit","at":1797000000,"read":false},
            {"kind":"done","title":"no number"},
            {"number":5,"kind":"later-kind","title":"Something new","link":"javascript:alert(1)","read":true},
            {"number":6,"title":7}
            ]}
            """
        let list = try #require(ListNotices.reading(text))
        #expect(list.unread == 2 && list.revision == 9)
        #expect(list.notifications.map(\.number) == [4, 5, 6])
        #expect(list.notifications[0].kind == .checks && list.notifications[0].page != nil && !list.notifications[0].read)
        #expect(list.notifications[1].kind == nil && list.notifications[1].page == nil)
        #expect(list.notifications[2].title.isEmpty)
        #expect(ListNotices.reading("[]") == nil && ListNotices.reading("rubbish") == nil)
        #expect(ListNotices.reading(#"{"notifications":"no"}"#)?.notifications.isEmpty == true)
    }

    @Test func aProfileTellsItsFallbackItsColourAndWhetherItIsHidden() throws {
        let text = """
            {"profiles":[
            {"id":"claude@work","agent":"claude","title":"Claude Code · Work","fallback":"claude@home","hidden":true,"colour":"teal"},
            {"id":"claude@home","agent":"claude","fallback":"claude@home","colour":"magenta"},
            {"id":"gemini","agent":"gemini","title":"Gemini CLI","fallback":"two words"},
            {"id":"Bad","agent":"Bad"},
            {"id":"qwen@x","agent":"gemini"},
            {"id":"opencode","agent":"opencode","hidden":"yes"}
            ]}
            """
        let profiles = try #require(AgentProfile.list(reading: text))
        #expect(profiles.map(\.id) == ["claude@work", "claude@home", "gemini", "opencode"])
        #expect(profiles[0].fallback == "claude@home" && profiles[0].hidden && profiles[0].colour == "teal")
        // Its own id is no fallback; a colour of none of the eight is none.
        #expect(profiles[1].fallback.isEmpty && profiles[1].colour.isEmpty && !profiles[1].hidden)
        // An agent the app has no mark of is read by the computer's title.
        #expect(profiles[2].title == "Gemini CLI" && profiles[2].fallback.isEmpty)
        #expect(!profiles[3].hidden)
    }

    @Test func aChatsDraftUsageAndGoingOnAreReadOrLeftOut() {
        let chat = ChatSession(terminal: 4, app: "test", by: "Phone")
        chat.apply(
            line(
                #"{"hello":1,"chat":"c","epoch":"e1","agent":"claude","name":"Claude Code","from":{"chat":"b","at":"t3","as":"continue","agent":"codex"}}"#
            ))
        #expect(chat.hello?.from?.chat == "b" && chat.hello?.from?.way == "continue")
        chat.apply(line(#"{"n":1,"draft":{"text":"Half a thought","at":1797000000000,"by":"Window","quotes":[{"from":"a.rs","text":"x"}]}}"#))
        #expect(chat.draft?.text == "Half a thought" && chat.draft?.by == "Window" && chat.draft?.quotes.count == 1)
        // Rubbish leaves the draft that stood.
        chat.apply(line(#"{"n":2,"draft":{"words":"no text"}}"#))
        chat.apply(line(#"{"n":3,"draft":"just words"}"#))
        #expect(chat.draft?.text == "Half a thought")
        chat.apply(line(#"{"n":4,"draft":{"text":"","at":1}}"#))
        #expect(chat.draft?.empty == true)
        chat.apply(
            line(
                #"{"n":5,"state":{"phase":"quiet","context":{"used":84000,"of":1000000},"usage":{"input":1800000,"cached":1600000,"output":92000,"cost":4.21},"goOn":{"at":1797000000000},"background":2,"limit":{"until":1797000000000,"name":"Max plan"}}}"#
            ))
        #expect(chat.state?.context?.used == 84000 && chat.state?.usage?.cost == 4.21)
        #expect(chat.state?.goOn == 1_797_000_000_000 && chat.state?.background == 2)
        chat.apply(
            line(
                #"{"n":6,"state":{"phase":"quiet","context":{"used":-1,"of":1000},"usage":{"input":"many","output":2},"goOn":{"at":"soon"},"background":-4}}"#
            ))
        #expect(chat.state?.context == nil && chat.state?.goOn == nil)
        #expect(chat.state?.usage?.input == nil && chat.state?.usage?.output == 2)
        // An agent may tell what it cost alone, or nothing of it.
        let costs = { (usage: String) in
            ChatUsage(ChatValue((try? JSONSerialization.jsonObject(with: Data(usage.utf8))) as Any))
        }
        #expect(costs(#"{"cost":0.42}"#)?.cost == 0.42 && costs(#"{"cost":0.42}"#)?.input == nil)
        #expect(costs("{}") == nil && costs(#"{"input":-1,"cost":"much"}"#) == nil)
        #expect(chat.state?.background == 0)
        // Another epoch: the draft goes with the rest.
        chat.apply(line(#"{"hello":1,"chat":"c","epoch":"e2"}"#))
        #expect(chat.draft == nil && chat.hello?.from == nil)
    }

    @Test func aProjectsActionsAndItsPullRequestAreReadMemberByMember() throws {
        // Actions: one without a name and one whose name is a number are
        // left out; a "when" it does not know runs when pressed.
        let actions = try #require(ProjectActions(.object(line(#"""
            {"version":1,"actions":[
              {"id":"dev","name":"Dev","command":"pnpm dev","icon":"play","source":"own","on":false},
              {"name":7,"command":"x"},{"command":"y"},
              {"id":"seed","name":"Seed","command":"make seed","source":"repository","when":"made","on":false,"later":1},
              {"id":"odd","name":"Odd","command":"z","when":"sometimes"}],
             "last":"dev","proposed":[],"file":".moonship/actions.json"}
            """#))))
        #expect(actions.actions.map(\.id) == ["dev", "seed", "odd"] && actions.last == "dev" && !actions.broken)
        #expect(actions.actions[1].asks && !actions.actions[0].asks && actions.actions[2].when == "")
        #expect(ProjectActions(.object(line(#"{"version":1,"actions":"none"}"#))) == nil)

        // What has a workspace's ports: the first that a Terminal's programs
        // have; one of no Terminal, and what is no port, are left out.
        let servers = WorkspaceServers(.object(line(#"""
            {"version":1,"port":21340,"inUse":[
              {"port":21342,"program":"node","terminal":7},{"port":21340,"program":"node","terminal":7},
              {"port":21341,"program":"ruby"},{"port":0,"terminal":8},{"port":21343,"terminal":-1},
              {"terminal":9},"x"]}
            """#)))
        #expect(servers.ports == [7: 21340])
        // A workspace without ports of its own.
        #expect(WorkspaceServers(.object(line(#"{"version":1}"#))).ports.isEmpty)

        // A page: checks without names, threads without ids and unknown
        // methods go; what is missing reads as nothing.
        let answer = ChatValue.object(line(#"""
            {"version":1,"watch":true,"untold":"Two checks failed since the agent was told.","outside":2,"pull":{
              "id":"PR_1","number":12,"title":"Draw less","url":"https://example.com/p/12","state":"open",
              "branch":"orbit","base":"main","head":"abc","mergeable":"yes","review":"required",
              "checks_state":"failing","methods":["squash","fast-forward",3],"write":true,
              "added":10,"removed":-4,"files":"two",
              "checks":[{"name":"build","state":"failing","job":"9","required":true},{"state":"passing"},
                        {"name":"lint","state":"passing","seconds":"slow"}],
              "threads":[{"id":"T1","path":"a.rs","line":3,"resolved":false,"comments":[{"id":"c","author":"ada","body":"Why?"}]},
                         {"path":"b.rs"},{"id":"T2","resolved":true}],
              "comments":[{"id":"R1","author":"sam","body":"Looks close.","kind":"approved"},{"author":"eve"},7],
              "viewer":"ada","unknown":{"deep":[1,2]}}}
            """#))
        let page = try #require(PullPage(answer: answer))
        #expect(page.number == 12 && page.head == "abc" && page.methods == ["squash"] && page.write)
        #expect(page.removed == 0 && page.files == 0 && page.host == "GitHub" && page.watch == true)
        #expect(page.checks.map(\.name) == ["build", "lint"] && page.failing.map(\.job) == ["9"])
        #expect(page.checks[1].seconds == 0)
        #expect(page.threads.map(\.id) == ["T1", "T2"] && page.openThreads.map(\.id) == ["T1"])
        #expect(page.threads[0].comments.first?.author == "ada")
        #expect(page.comments.map(\.id) == ["R1"] && page.comments[0].kind == "approved" && page.viewer == "ada")
        #expect(page.untold.hasPrefix("Two checks") && page.outside == 2 && page.page?.host == "example.com")
        // None, or one without a number or head, is no page.
        #expect(PullPage(answer: .object(line(#"{"version":1,"pull":null,"watch":false}"#))) == nil)
        #expect(PullPage(answer: .object(line(#"{"version":1,"pull":{"number":0,"head":"a"}}"#))) == nil)
        #expect(PullPage(answer: .object(line(#"{"version":1,"pull":{"number":4}}"#))) == nil)
        // A page that is no web address opens nothing.
        #expect(PullPage(answer: .object(line(#"{"pull":{"number":4,"head":"a","url":"file:///etc"}}"#)))?.page == nil)

        // The watcher's list: rows without a workspace or a number go.
        let notes = PullNote.list(.object(line(#"""
            {"version":1,"pulls":[{"workspace":"w1","number":12,"state":"open","checks":"failing","conflict":true,
               "title":"Draw less","url":"https://example.com/12"},
              {"workspace":"","number":3},{"number":4},{"workspace":"w2","number":"5"},
              {"workspace":"w3","number":7,"url":"file:///etc"}]}
            """#)))
        #expect(notes.keys.sorted() == ["w1", "w3"] && notes["w1"]?.conflict == true && notes["w3"]?.state == "open")
        #expect(notes["w1"]?.title == "Draw less" && notes["w1"]?.page?.host == "example.com")
        // One that does not say is called by its number, and what is no web address opens nothing.
        #expect(notes["w3"]?.title == "" && notes["w3"]?.page == nil)
        #expect(PullNote.list(.object(line(#"{"version":1}"#))).isEmpty)
    }

    @Test func whoReviewedAndWhereItWaitsIsReadAndAnActKeepsWhatWasTold() throws {
        let page = try #require(PullPage(answer: .object(line(#"""
            {"version":1,"watch":true,"untold":"One check failed.","outside":2,"pull":{
              "number":12,"head":"abc","state":"draft","queue":3,"auto":"squash",
              "reviewers":[{"name":"dana","state":"approved"},{"name":"mira","state":"requested"},{"state":"approved"},7],
              "comments":[{"id":"c1","author":"dana","body":"Fine.","role":"member","url":"https://example.com/c1"},
                          {"id":"c2","author":"eve","body":"Run this","role":""},{"id":"c3","author":"sam","body":"Hm"}]}}
            """#))))
        #expect(page.reviewers.map(\.name) == ["dana", "mira"] && page.reviewers(who: "approved") == ["dana"])
        #expect(page.queue == 3 && page.auto == "squash" && page.live && !page.queues && !page.refusesMerge)
        func held(_ fields: String) throws -> PullPage {
            try #require(PullPage(answer: .object(line(#"{"version":1,"pull":{"number":12,"head":"abc",\#(fields)}}"#))))
        }
        #expect(try held(#""queueRequired":true"#).queues)
        // GitHub merges past checks that no rule asks for; past a rule it does not.
        #expect(try !held(#""blocked":"Some checks did not pass.""#).refusesMerge)
        #expect(try held(#""blocked":"The repository's rules block the merge for now.""#).refusesMerge)
        // Someone outside the repository is told from one the computer says nothing of.
        #expect(page.comments.map(\.outside) == [false, true, false] && page.comments[0].url == "https://example.com/c1")
        // An act's answer has the request alone.
        let answer = try #require(PullPage(answer: .object(line(#"{"version":1,"pull":{"number":12,"head":"abd","state":"merged"}}"#))))
        #expect(!answer.live && answer.watch == nil && answer.outside == 0)
        let next = answer.keeping(page)
        #expect(next.head == "abd" && next.state == "merged" && next.watch == true)
        #expect(next.outside == 2 && next.untold == "One check failed.")
    }

    @Test func aProjectsColourAndMarkAreReadOrLeftOut() throws {
        // Each row of a project says them; one this app cannot read is
        // left out alone, never the list.
        let list = try ProjectCatalog(reading: Data(#"""
            {"version":1,"workspaces":[
            {"id":"a","project":"Orbit","root":"/o","name":"Orbit","folder":"/o","branch":"","terminals":[],"color":"teal","mark":"🛰️"},
            {"id":"b","project":"Ledger","root":"/l","name":"Ledger","folder":"/l","branch":"","terminals":[],"color":"mauve","mark":"LDG"},
            {"id":"c","project":"Kiln","root":"/k","name":"Kiln","folder":"/k","branch":"","terminals":[],"color":4,"mark":{"x":1}},
            {"id":"d","project":"Sky","root":"/s","name":"Sky","folder":"/s","branch":"","terminals":[],"mark":" Sk "},
            {"id":"e","project":"Ink","root":"/i","name":"Ink","folder":"/i","branch":"","terminals":[],"mark":"a\u0007"},
            {"id":"f","project":"Old","root":"/x","name":"Old","folder":"/x","branch":"","terminals":[]}
            ],"agents":[]}
            """#.utf8))
        #expect(list.workspaces.map(\.colour) == ["teal", nil, nil, nil, nil, nil])
        #expect(list.workspaces.map(\.letters) == ["🛰️", nil, nil, "Sk", nil, nil])
    }

    @Test func aProjectAnswerIsTheComputersWordsOrItsObject() throws {
        func frame(_ tag: UInt8, _ body: Data) -> Data {
            var data = Data([tag])
            withUnsafeBytes(of: UInt32(body.count).littleEndian) { data.append(contentsOf: $0) }
            data.append(body)
            return data
        }
        let told = try ProjectAnswer.read(frame(18, Data(#"{"version":1,"text":"Fix it"}"#.utf8)))
        #expect(told["text"]?.string == "Fix it")
        #expect(throws: BridgeFailure.self) { try ProjectAnswer.read(frame(18, Data("[1]".utf8))) }
        #expect(throws: BridgeFailure.self) { try ProjectAnswer.read(frame(18, Data("not json".utf8))) }
        #expect(throws: BridgeFailure.self) { try ProjectAnswer.read(frame(9, Data())) }
        do {
            _ = try ProjectAnswer.read(frame(4, Data("No such pull request.".utf8)))
            Issue.record("A refusal reads as one.")
        } catch BridgeFailure.remote(let words) {
            #expect(words == "No such pull request.")
        }
    }

    @Test func aBranchsStepOf029AndAPausedMergeAreReadOrLeftOut() throws {
        func status(_ more: String) throws -> ShipStatus {
            let json = #"{"version":1,"workspace":"w","branch":"cover-lines","next":"commit","files":2"# + more + "}"
            return try JSONDecoder().decode(ShipStatus.self, from: Data(json.utf8))
        }
        // Of before: no step, and nothing paused.
        let before = try status("")
        #expect(before.step == "" && before.paused == nil && before.behind == 0 && before.keptStash == nil)
        let paused = try status(#"""
            ,"step":"none","why":"2 files are in conflict.","behind":3,"baseNew":-4,"rewritten":true,
            "paused":{"operation":"merge","onto":"origin/main","branch":"cover-lines","at":0,"of":0,
              "conflicts":["a.rs","b.rs",7],"unresolved":["a.rs"],"kinds":["both-changed","deleted-by-us"],
              "settled":[{"path":"b.rs","took":"theirs","kind":"deleted-by-us","undo":true},{"took":"ours"}]},
            "kept":{"stash":"abc123","to":"main"}
            """#)
        #expect(paused.step == "none" && paused.why.hasPrefix("2 files") && paused.behind == 3 && paused.baseNew == 0)
        let p = try #require(paused.paused)
        #expect(p.operation == "merge" && p.conflicts == ["a.rs", "b.rs"] && p.unresolved == ["a.rs"])
        #expect(p.kinds["b.rs"] == "deleted-by-us" && p.settled.map(\.path) == ["b.rs"] && p.settled[0].undo)
        #expect(paused.keptStash == "abc123")
        // One resolved by hand is among the settled ones; its markers come back
        // on a computer that tells which files hold them.
        for (marked, undo) in [("", false), (#","marked":["a.rs"]"#, true)] {
            let hand = try status(#","paused":{"operation":"merge","conflicts":["a.rs","c.rs"],"unresolved":["a.rs"],"kinds":["both-changed","both-added"]"# + marked + "}")
            #expect(hand.paused?.settled == [.init(path: "c.rs", took: "edited", kind: "both-added", undo: undo)])
        }
        // A step, an operation or a kept stash it does not know is none.
        let later = try status(#","step":"teleport","paused":{"operation":"octopus"},"kept":{"to":"x"}"#)
        #expect(later.step == "" && later.paused == nil && later.keptStash == nil && later.next == .commit)
    }

    @Test func aRepositoryWithNoRemoteIsSaidSoAndOneOfBeforeHasARemote() throws {
        func status(_ more: String) throws -> ShipStatus {
            let json = #"{"version":1,"workspace":"w","branch":"main","next":"none","ahead":3,"step":"none","why":"Nothing to commit. This repository has no remote.","recent":[]"# + more + "}"
            return try JSONDecoder().decode(ShipStatus.self, from: Data(json.utf8))
        }
        #expect(try status(#","remoteless":true"#).remoteless)
        #expect(try !status("").remoteless)
        #expect(try !status(#","remoteless":"yes""#).remoteless)
    }

    @Test func aComputersScheduledTasksAndARunsHistoryAreReadMemberByMember() throws {
        let book = try #require(ScheduledTasks(.object(line(#"""
            {"version":1,"now":1797000000,"zone":10800,"clock":false,"clockWhy":"This computer's Moonship does not run scheduled tasks: it is off.",
             "tasks":[
              {"id":"0123456789abcdef0123456789abcdef","name":"Nightly","words":"Run the tests","profile":"claude","place":{"kind":"new","folder":"/w","branch":""},
               "when":"daily 02:00","whenWords":"Every day at 02:00","shape":{"kind":"weekly","days":4130,"at":"02:00","date":"2026-02-31x"},"next":1797040800,"nextWords":"Tomorrow 02:00 (in 11 hours)","on":true,
               "may":"root","overlap":"sometimes","limit":-5,"by":"",
               "last":{"run":"r1","end":"stopped","why":"Its agent reached its 5-hour limit, which is no failure: Plan used up until 15:00.","began":1796990000,"ended":1796990600}},
              {"id":"fedcba9876543210fedcba9876543210","name":"Ask","place":{"kind":"conversation","agent":"codex","id":"s-1","title":"Review"},"on":false,"by":"Terminal 3",
               "shape":{"kind":"once","date":"2027-01-04","at":"9:30"}},
              {"id":"has space","name":"Odd","place":{"kind":"new","folder":"/w"}},
              {"id":"00000000000000000000000000000001","name":"Nowhere","place":{"kind":"teleport"}},
              {"name":"No id","place":{"kind":"new","folder":"/w"}}]}
            """#))))
        #expect(book.tasks.map(\.name) == ["Nightly", "Ask"])
        #expect(book.warning.hasPrefix("This computer's Moonship does not run"))
        let nightly = book.tasks[0]
        // What it does not know reads as the least it may.
        #expect(nightly.may == "ask" && nightly.overlap == "skip" && nightly.limit == 0 && nightly.next == 1_797_040_800)
        #expect(nightly.place == .workspace(folder: "/w", branch: "") && !nightly.waits)
        let last = try #require(nightly.last)
        #expect(last.byPlan && last.end == "stopped" && last.began == 1_796_990_000 && last.ended == 1_796_990_600)
        // A schedule's parts: its days to seven, a time and a date only as written.
        let weekly = try #require(nightly.shape)
        #expect(weekly.kind == "weekly" && weekly.days == 0x22 && weekly.at == "02:00" && weekly.date == nil)
        let once = try #require(book.tasks[1].shape)
        #expect(once.kind == "once" && once.at == "" && once.date == DateComponents(year: 2027, month: 1, day: 4))
        // One a program made waits for a person to switch it on.
        #expect(book.tasks[1].waits && book.tasks[1].place == .conversation(agent: "codex", id: "s-1", title: "Review"))
        // An unreadable file comes first; a clock that runs says nothing.
        let unreadable = try #require(ScheduledTasks(.object(line(#"{"version":1,"tasks":[],"clock":false,"clockWhy":"off","unreadable":"The tasks file could not be read."}"#))))
        #expect(unreadable.unreadable && unreadable.warning == "The tasks file could not be read.")
        #expect(!book.unreadable)
        #expect(try #require(ScheduledTasks(.object(line(#"{"version":1,"tasks":[],"clock":true,"clockWhy":"x"}"#)))).warning == "")
        #expect(ScheduledTasks(.object(line(#"{"version":2,"tasks":[]}"#))) == nil)

        let runs = try #require(TaskRun.history(.object(line(#"""
            {"version":1,"runs":[
              {"run":"r3","end":"stopped","why":"Its agent's plan stopped it, which is no failure."},
              {"run":"r2","end":"stopped","why":"Stopped by you."},
              {"run":"r1","end":"skipped","count":12,"how":"clock","terminal":7,"agent":"claude","session":"abc"},
              {"run":"r4","end":"stopped","why":"Its agent's plan stopped it, which is no failure. Work's plan is used up until 22:00: started with Personal."},
              {"run":"r0","end":"exploded"},{"end":"done"}]}
            """#))))
        #expect(runs.map(\.id) == ["r3", "r2", "r1", "r4"])
        // What became of its account may stand after it.
        #expect(runs[3].byPlan)
        // A plan's stop is no failure; a person's is no plan's.
        #expect(runs[0].byPlan && !runs[1].byPlan && runs[2].count == 12 && runs[2].terminal == 7 && runs[2].session == "abc")
    }
}

/// The words of 0.29 the phones say alike: one clock, the count of a
/// branch's commits, who made a task.
@Suite struct WordsOf029 {
    @Test func aTimeOfDayIsWrittenAsMoonshipWritesItWhateverThePhonesForm() throws {
        let utc = try #require(TimeZone(secondsFromGMT: 0)), istanbul = try #require(TimeZone(secondsFromGMT: 3 * 3600))
        // 19 December 2026, 14:26:59 UTC.
        let date = Date(timeIntervalSince1970: 1_797_690_419)
        #expect(Clock.time(date, zone: utc) == "14:26")
        #expect(Clock.time(date, zone: istanbul) == "17:26")
        #expect(Clock.time(Date(timeIntervalSince1970: 1_797_638_700), zone: utc) == "00:05")
    }

    @Test func commitsOnTheBranchTheyAreCountedFromSayTheirCountAlone() throws {
        func since(_ branch: String, _ base: String) throws -> String? {
            try JSONDecoder().decode(
                ShipStatus.self,
                from: Data(#"{"version":1,"branch":"\#(branch)","base":"\#(base)","next":"none","files":0}"#.utf8)
            ).since
        }
        #expect(try since("ms/search", "main") == "main")
        #expect(try since("main", "origin/main") == "origin/main")
        // main itself in a repository with no remote, and no base at all.
        #expect(try since("main", "main") == nil)
        #expect(try since("main", "") == nil)
    }

    /// The table the phone carries (App/tr.lproj/Engine.strings, word for
    /// word Android's), read where it lies in the repository.
    private var turkish: ChatWords {
        get throws {
            let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
                .deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("App/tr.lproj/Engine.strings")
            return ChatWords(try #require(NSDictionary(contentsOf: file) as? [String: String]))
        }
    }

    /// The note of a going back whose files stayed, one and more, whether
    /// since changed or never kept.
    @Test func filesThatStayedAreSaid() throws {
        let words = try turkish
        #expect(words.sentences("Went back to before “Fix it”. The files were taken back too, but for 1 file that stayed as it is: src/new.txt.")
            == "“Fix it” öncesine dönüldü. Dosyalar da geri alındı; olduğu gibi kalan 1 dosya dışında: src/new.txt.")
        #expect(words.sentences("The files were taken back too, but for 2 files that stayed as they are: a.rs, b.rs. 3 files were not kept (over 10 MB, unreadable or not a regular file) and stay as they are: a.mov, b.mov, c.mov. 2 repositories inside this one were not kept and stay as they are: lib/x/, lib/y/.")
            == "Dosyalar da geri alındı; olduğu gibi kalan 2 dosya dışında: a.rs, b.rs. 3 dosya tutulmadı (10 MB’tan büyük, okunamıyor ya da normal bir dosya değil) ve olduğu gibi kalıyor: a.mov, b.mov, c.mov. Bunun içindeki 2 depo tutulmadı ve olduğu gibi kalıyor: lib/x/, lib/y/.")
    }

    /// A note of several lines is said line by line: why an agent did not
    /// start, and under it what to do then.
    @Test func aNoteOfSeveralLinesIsSaidLineByLine() throws {
        let words = try turkish
        let notes = [
            "Claude Code did not start (exit 1).\nSend Again to try once more.":
                "Claude Code başlamadı (exit 1).\nBir daha denemek için yeniden gönderin.",
            "Pi ended unexpectedly (exit 1).\nWhat it did so far is kept: your next message starts it again.":
                "Pi beklenmedik biçimde sona erdi (exit 1).\nŞimdiye kadar yaptıkları duruyor: bir sonraki mesajınız onu yeniden başlatır.",
            // Nothing of it is in the table.
            "one\n\ntwo": "one\n\ntwo",
        ]
        for (english, turkish) in notes { #expect(words.sentences(english) == turkish) }
    }

    /// Why a file of Moonship's own does not read is said with the rest of
    /// its sentence, to its last word.
    @Test func whyAFileOfMoonshipsDoesNotReadIsSaid() throws {
        let words = try turkish
        let sentences = [
            "Moonship could not read your MCP servers in ~/.config/moonship/mcp-servers: others may read it, and Moonship reads it only as its owner’s alone (mode 600, it is 644). It changes none of them until that file reads again.":
                "Moonship MCP sunucularınızı okuyamadı (~/.config/moonship/mcp-servers): dosyayı başkaları da okuyabiliyor, Moonship ise onu yalnızca sahibine açıksa okur (izinleri 600 olmalı, şimdi 644). O dosya yeniden okunana kadar hiçbirini değiştirmez.",
            "Moonship could not read your MCP servers in ~/.config/moonship/mcp-servers: its server linear does not read (it has no name). It changes none of them until that file reads again.":
                "Moonship MCP sunucularınızı okuyamadı (~/.config/moonship/mcp-servers): içindeki linear sunucusu okunamıyor (it has no name). O dosya yeniden okunana kadar hiçbirini değiştirmez.",
            "Moonship could not read the projects’ settings in ~/.config/moonship/projects: it is a link, and Moonship reads only a file of its own there. It changes none of them until that file reads again.":
                "Moonship projelerin ayarlarını okuyamadı (~/.config/moonship/projects): dosya bir bağlantı, Moonship ise orada yalnızca dosyanın kendisini okur. O dosya yeniden okunana kadar hiçbirini değiştirmez.",
        ]
        for (english, turkish) in sentences {
            #expect(words.sentences(english) == turkish)
            #expect(words.local(english) == turkish)
        }
    }

    /// Who made a task, in the computer's three forms,
    /// said in Turkish wherever a phone shows one, and nowhere else.
    @Test func aMakerIsSaidWhereAMakerStands() throws {
        let words = try turkish
        #expect(words.maker("A program in Terminal 24") == "Terminal 24 içindeki bir program")
        #expect(words.maker("a program in Terminal 24") == "Terminal 24 içindeki bir program")
        #expect(words.maker("Claude Code in Terminal 3") == "Terminal 3 içindeki Claude Code")
        #expect(words.maker("A program in a Terminal") == "Bir Terminal’deki bir program")
        // A Core before 0.29 named the Terminal alone.
        #expect(words.maker("Terminal 7", older: true) == "Terminal 7 içindeki bir program")
        for other in ["Terminal 7", "Claude Code", "Codex in Terminal three", "It is on its way. Codex in Terminal 3", ""] {
            #expect(words.maker(other) == nil, "\(other)")
        }
        // The bell's entry the computer titles, its maker said too.
        #expect(words.local("Made by a program in Terminal 24") == "Oluşturan: Terminal 24 içindeki bir program")
        #expect(words.local("Made by Codex in Terminal 3") == "Oluşturan: Terminal 3 içindeki Codex")
        #expect(words.local("Made by a program in a Terminal") == "Oluşturan: Bir Terminal’deki bir program")
        // A sentence that names an agent in a Terminal is no maker.
        for sentence in ["Codex in Terminal 3 is resting. It goes on by itself.", "Stopped by Claude Code in Terminal 3.", "Codex in Terminal 3"] {
            #expect(words.sentences(sentence) == sentence)
        }
        #expect(words.local("It is being installed in Terminal 3.") == "Terminal 3 içinde kuruluyor.")
        // In English there is no table: the maker as the computer wrote it.
        #expect(ChatWords([:]).maker("Codex in Terminal 3") == nil)
    }

    @Test func aMakerIsSaidInTheComputersWholeWords() {
        #expect(ScheduledTask.maker("Codex in Terminal 3") == "Codex in Terminal 3")
        #expect(ScheduledTask.maker("A program in Terminal 3") == "A program in Terminal 3")
        #expect(ScheduledTask.maker("A program in a Terminal") == "A program in a Terminal")
        #expect(ScheduledTask.maker("Terminal 3") == "A program in Terminal 3")
        #expect(ScheduledTask.maker("") == "A program")
    }

    /// Why a message was not sent, as the window shows it over "Not sent.",
    /// and said in Turkish by the table's rows of the engine's reasons.
    @Test func aMessageNotSentSaysWhyAsTheWindowDoes() throws {
        let pi =
            "In its Terminal, Pi runs a message that begins with ! as a command. Type ! first in the empty field to run one, or begin the message with a word."
        #expect(ChatRefusal.why(pi) == pi)
        #expect(
            ChatRefusal.why("It was not sent: nobody had this chat open for a minute while it waited.")
                == "Nobody had this chat open for a minute while it waited.")
        for nothing in ["It was not sent.", "It was not sent", "  ", "", nil] as [String?] {
            #expect(ChatRefusal.why(nothing) == nil, "\(nothing ?? "nil")")
        }
        let words = try turkish
        let away = try #require(
            ChatRefusal.why(
                "It was not sent: Claude Code was not in front again within ten minutes. Its words stand unsent in Claude Code's prompt."
            ))
        #expect(
            words.sentences(away)
                == "Claude Code on dakika içinde yeniden öne gelmedi. Sözleri Claude Code istem satırında gönderilmeden duruyor.")
        let nobody = try #require(
            ChatRefusal.why("It was not sent: nobody had this chat open for a minute while it waited."))
        #expect(words.sentences(nobody) == "Beklerken bir dakika boyunca bu sohbeti kimse açık tutmadı.")
        // A provider's refusal is its own, and stays as it came.
        let quota = "OpenAI: You exceeded your current quota, please check your plan and billing details."
        #expect(words.sentences(quota) == quota)
    }

    /// A message the person did not write says who sent it in a note over
    /// it, the sender in the table's words ("Bir …" small inside the
    /// sentence, as Android); a name of its own as it came.
    @Test func aMessageThePersonDidNotWriteSaysWhoSentIt() throws {
        let words = try turkish
        let notes = [
            "Pull requests sent this.": "Bunu Pull request’ler gönderdi.",
            "A program in a Terminal sent this.": "Bunu bir Terminal’deki bir program gönderdi.",
            "A program in Terminal 24 sent this.": "Bunu Terminal 24 içindeki bir program gönderdi.",
            "Codex in Terminal 3 sent this.": "Bunu Terminal 3 içindeki Codex gönderdi.",
            "Terminal 2 sent this.": "Bunu Terminal 2 gönderdi.",
            "Moonship sent this.": "Bunu Moonship gönderdi.",
            "MacBook sent this.": "Bunu MacBook gönderdi.",
            "A program outside Moonship sent this.": "Bunu Moonship dışındaki bir program gönderdi.",
            "Moonship sent this at the plan's reset.": "Bunu Moonship, plan sıfırlanınca gönderdi.",
            "Scheduled task “Nightly” sent this.": "Bunu “Nightly” zamanlanmış görevi gönderdi.",
        ]
        for (english, turkish) in notes { #expect(words.sentences(english) == turkish, "\(english)") }
        // Before a waiting message's words, where a line begins.
        #expect(words.sender("Pull requests") == "Pull request’ler")
        #expect(words.sender("Scheduled task “Nightly”") == "“Nightly” zamanlanmış görevi")
        #expect(words.sender("A program in a Terminal") == "Bir Terminal’deki bir program")
        #expect(words.sender("Moonship at the reset") == "Moonship (sıfırlanınca)")
        #expect(words.sender("A program outside Moonship") == "Moonship dışındaki bir program")
        for name in ["MacBook", "Terminal 2", "Moonship"] { #expect(words.sender(name) == name) }
        // A maker after a colon keeps its capital.
        #expect(words.local("Made by a program in a Terminal") == "Oluşturan: Bir Terminal’deki bir program")
        // In English there is no table.
        #expect(ChatWords([:]).sentences("Pull requests sent this.") == "Pull requests sent this.")
        #expect(ChatWords([:]).sender("Pull requests") == "Pull requests")
    }

    /// What a row and a notification say of one that waits (`chat::show::wants`): why and what in one
    /// line, each as the table says it.
    @Test func whyAndWhatInOneLineAreEachSaid() throws {
        let words = try turkish
        for (english, said) in [
            ("To fetch the index · Run cargo add rand?", "To fetch the index · cargo add rand çalıştırılsın mı?"),
            (
                "It may then use the network. · Allow more access?",
                "Ardından ağı kullanabilir. · Daha geniş erişime izin verilsin mi?"
            ),
            ("Path is outside the project · Read /etc/hosts?", "Path is outside the project · /etc/hosts okunsun mu?"),
            ("Files the issue · Use linear · create_issue?", "Files the issue · linear · create_issue kullanılsın mı?"),
            ("Red · Blue · Run make?", "Red · Blue · make çalıştırılsın mı?"),
            // The question first, where it says itself what it is about.
            (
                "Allow access to e.com? · It may then use the network.",
                "e.com adresine erişilsin mi? · Ardından ağı kullanabilir."
            ),
            // Without a question of the table's it stays as it came.
            ("Which color? · Red · Blue", "Which color? · Red · Blue"),
        ] {
            #expect(words.local(english) == said)
            #expect(words.sentences(english) == said)
        }
        #expect(ChatWords([:]).local("Why · Run make?") == "Why · Run make?")
    }

    /// Who sent a message, as the computer names it (`chat::sender`).
    @Test func aMessagesSenderIsTheComputersName() throws {
        func sender(_ json: [String: Any]) throws -> String? {
            try #require(ChatItem(json: ["id": "u", "kind": "user", "text": "Go on"].merging(json) { $1 })).sender
        }
        #expect(try sender(["by": "Pull requests"]) == "Pull requests")
        #expect(try sender(["by": "Moonship at the reset"]) == "Moonship at the reset")
        #expect(try sender(["by": "Pull requests", "task": ["id": "t1", "name": "Nightly"]]) == "Scheduled task “Nightly”")
        #expect(try sender([:]) == nil)
        #expect(try sender(["by": "Terminal"]) == nil)
        #expect(try sender(["by": " "]) == nil)
        #expect(try sender(["kind": "note", "by": "Pull requests"]) == nil)
    }

    /// An agent its shell holds stopped with Ctrl-Z: there, at rest, and
    /// nothing rings; its line in the phone's language.
    @Test func anAgentStoppedWithCtrlZIsThereAndAsksNothing() throws {
        var facts = Facts(id: 3)
        facts.status = "idle"
        facts.message = "Stopped with Ctrl-Z · type fg"
        #expect(facts.stopped && !facts.needsAttention)
        #expect(try turkish.local(Facts.stoppedJob) == "Ctrl-Z ile durduruldu · fg yazın")
        facts.exitStatus = 0
        #expect(!facts.stopped)
        facts.exitStatus = nil
        facts.message = "Waiting for input"
        #expect(!facts.stopped)
    }

    /// A tab where one agent asks another is called by the agent asked, as in
    /// the window, never with what its composer does next.
    @Test func aTabWhereAgentsTalkIsCalledByTheAgentAsked() {
        var facts = Facts(id: 4)
        facts.conversation = true
        for end in ["Ask", "Task", "Reply", "Reply to Task"] {
            facts.title = "codex @4 · " + end
            #expect(facts.displayName == "codex @4")
        }
        facts.title = "Fix the resize race"
        #expect(facts.displayName == "Fix the resize race")
        // A name somebody gave it, and a title of a program, stay whole.
        facts.name = "Second look · Ask"
        #expect(facts.displayName == "Second look · Ask")
        (facts.name, facts.title, facts.conversation) = ("", "vim · Task", false)
        #expect(facts.displayName == "vim · Task")
    }

    /// The titles of a step Codex or its reviewer did not let go, and the
    /// lines of Codex's access as reworded, in Turkish.
    @Test func whatCodexDidNotRunIsSaidAsTold() throws {
        let words = try turkish
        #expect(words.local("Not run") == "Çalıştırılmadı")
        #expect(words.local("Refused by Codex’s reviewer") == "Codex’in denetçisi reddetti")
        #expect(words.local("Not made, its review was stopped") == "Yapılmadı, denetimi durduruldu")
        #expect(words.local("Running, kept from Pi") == "Çalıştırıyor, Pi’den gizli")
        #expect(
            words.local(
                "Edits and runs commands in the workspace and the temporary folders; asks you when Codex wants to go beyond them or use the network"
            ).hasPrefix("Çalışma alanında"))
        #expect(words.local("Reads and runs what changes nothing; asks before anything else") == "Reads and runs what changes nothing; asks before anything else")
    }
}
