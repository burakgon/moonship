import Foundation
import Testing

@testable import MoonshipBridge

private func value(_ json: String) throws -> ChatValue {
    try JSONDecoder().decode(ChatValue.self, from: Data(json.utf8))
}

private func catalog(_ whole: String) throws -> ProjectCatalog {
    try ProjectCatalog(reading: Data("{\"version\":1,\"agents\":[],\(whole)}".utf8))
}

private let row = #""name":"main","branch":"main","git":true,"stage":"","issue":"""#

/// What a computer tells of starts that make, clone or add their folder first,
/// and what it is asked with (0.50).
@Suite struct StartsOnAComputer {
    @Test func theListTellsWhatAProjectsFolderHasAndWhatIsOnItsWay() throws {
        let list = try catalog(
            """
            "begin":1,"turns":1,"tempProjects":true,
            "workspaces":[{"id":"a","root":"/home/u/gum","project":"gum","folder":"/home/u/gum","terminals":[],\(row),
             "origin":"github.com/mira/gum","remotes":["github.com/charmbracelet/gum"],"gone":true,
             "moved":[{"terminal":9,"folder":"/home/u/gum","left":"a.py"},{"terminal":0}]},
             {"id":"b","root":"/home/u/notes","project":"notes","folder":"/home/u/notes","terminals":[],\(row)}],
            "temps":[{"id":"t","root":"/home/u","project":"u","folder":"/home/u","terminals":[7],"name":"u","branch":"",
             "git":false,"stage":"","issue":"","temp":true,"general":true,"saved":true,
             "made":[{"terminal":7,"folder":"/home/u/foto-adlari","name":"foto-adlari"}]},{"id":"broken"}],
            "coming":[{"id":"c","key":"k","folder":"/home/u/kalp","title":"kalp","address":"github.com/charm/kalp",
             "terminal":12,"state":"cloning","words":true,"since":1735300000},
             {"id":"d","key":"l","folder":"/home/u/deniz","state":"failed","why":"github.com did not answer."},
             {"id":"e","folder":"/home/u/ay","state":"failed","stopped":true},
             {"id":"a","folder":"/home/u/gum","state":"cloning"}]
            """)
        #expect(list.begins && list.turns)
        let gum = try #require(list.workspaces.first)
        #expect(gum.repository?.shown == "mira/gum")
        #expect(gum.upstreams == ["github.com/charmbracelet/gum"])
        #expect(gum.isGone)
        #expect(gum.moved.map(\.terminal) == [9])
        #expect(list.workspaces[1].repository == nil && !list.workspaces[1].isGone)
        // Work in no project is beside the projects, never one of them.
        #expect(list.workspaces.count == 2)
        let home = try #require(list.temps.first)
        #expect(list.temps.count == 1)
        #expect(home.isLoose && home.isGeneral && home.isSaved)
        #expect(home.made.first?.name == "foto-adlari")
        // One whose own row stands there by now is on its way no longer.
        #expect(list.coming.map(\.id.word) == ["c", "d", "e"])
        #expect(list.coming[0].terminal == 12)
        #expect(list.coming[0].repository?.shown == "charm/kalp")
        #expect(list.coming[1].state == .failed)
        #expect(list.coming[1].title == "deniz")
        #expect(list.coming.map(\.stopped) == [false, false, true])
    }

    @Test func aComputerOfBeforeTellsNoneOfIt() throws {
        let list = try catalog(
            #""workspaces":[{"id":"a","root":"/a","project":"a","folder":"/a","terminals":[1],\#(row)}]"#)
        #expect(!list.begins && !list.turns)
        #expect(list.temps.isEmpty && list.coming.isEmpty)
        #expect(list.workspaces[0].repository == nil && list.workspaces[0].moved.isEmpty)
    }

    @Test func thePlacesOfAComputerAreReadAndSaidShort() throws {
        let places = try #require(
            ComputerPlaces(
                value(
                    """
                    {"version":1,"home":"/Users/x","usual":"/Users/x/Developer","usualThere":true,
                     "last":["/Users/x/Developer/apps","/Users/x/Developer","none"],
                     "general":["/Users/x/Developer","/Users/x/Downloads"],"git":false,
                     "gitInstall":"xcode-select --install","github":"",
                     "folders":[{"folder":"/Users/x/Developer/gum","origin":"github.com/mira/gum","git":true,
                      "agents":["claude"],"last":1735300000},{"folder":"relative"},{"folder":"/srv/x"}]}
                    """)))
        #expect(places.last == ["/Users/x/Developer/apps"])
        #expect(!places.git && places.gitInstall == "xcode-select --install")
        #expect(places.gitHub == "")
        #expect(places.folders.map(\.name) == ["gum", "x"])
        #expect(places.folders[0].repository?.shown == "mira/gum" && places.folders[1].last == nil)
        #expect(places.short("/Users/x/Developer/gum") == "~/Developer/gum")
        #expect(places.short("/Users/xy/gum") == "/Users/xy/gum")
        #expect(places.short("/Users/x") == "~")
        #expect(places.whole("~/a/b/") == "/Users/x/a/b")
        #expect(places.whole(" /srv/x ") == "/srv/x")
        #expect(places.whole("a/b") == nil)
        #expect(ComputerPlaces(try value(#"{"version":1,"usual":"/a"}"#)) == nil)
        // Without its program there is no account to speak of.
        #expect(ComputerPlaces(try value(#"{"home":"/a","usual":"/a/b"}"#))?.gitHub == nil)
    }

    @Test func aLookAtAnAddressSaysWhatItLeadsTo() throws {
        let look = try #require(
            AddressLook(
                value(
                    """
                    {"version":1,"state":"open","why":"","origin":"github.com/charm/gum","server":"github.com",
                     "default":"main","branch":"","pull":{"number":812,"title":"Fix","branch":"fix/login","from":"a/gum"},
                     "signIn":"","folder":"/Users/x/Developer/charm/gum","byOwner":true}
                    """)))
        #expect(look.main == "main" && look.branch == nil && look.pull?.branch == "fix/login")
        #expect(look.byOwner && !look.refuses)
        func state(_ name: String) throws -> AddressLook? { AddressLook(try value(#"{"state":"\#(name)"}"#)) }
        #expect(try state("refused")?.refuses == true && state("missing")?.refuses == true)
        #expect(try state("silent")?.refuses == false && state("empty")?.refuses == false)
        func open(_ more: String) throws -> AddressLook? { AddressLook(try value(#"{"state":"open"\#(more)}"#)) }
        #expect(try open(#","why":"It has no branch fix/login.","default":"main""#)?.lacks == true)
        #expect(try open(#","branch":"fix/login""#)?.lacks == false && open("")?.lacks == false)
        #expect(try state("another") == nil)
    }

    @Test func whatStandsAtAFolderAndWhatStaysBehindIsRead() throws {
        let check = try #require(
            FolderCheck(
                value(
                    """
                    {"version":1,"folder":"/a/b","taken":"project","project":"p","makes":["/a"],"writes":false,
                     "inside":{"root":"/a","name":"acme"},"empty":false}
                    """)))
        #expect(check.taken == .project && check.project == "p" && check.makes == ["/a"])
        #expect(!check.writes && check.inside == "acme")
        #expect(FolderCheck(try value(#"{"folder":"/a","taken":""}"#))?.taken == nil)
        let left = StaysBehind(
            try value(
                #"{"commits":2,"changed":5,"private":[{"path":".env","size":812},{"path":"../up","size":1},{"path":"/etc/x"}]}"#
            ))
        #expect(left == StaysBehind(commits: 2, changed: 5, files: [PrivateFile(path: ".env", size: 812)]))
        #expect(StaysBehind(try value("{}")).nothing)
    }

    @Test func anOrderIsAskedForAsTheComputerReadsItAndComesBackTheSame() throws {
        var order = BeginOrder(kind: .clone, folder: "/Users/x/Developer/gum")
        order.address = "https://github.com/charm/gum/pull/812"
        order.pull = 812
        order.place = "branch"
        order.from = .init(computer: "Studio", root: "/Users/y/gum", files: [PrivateFile(path: ".env", size: 8)])
        order.start = .init(
            agent: "chat:claude@work", words: "Say “hello”/two\nlines", model: "opus", standard: true,
            awaits: [.init(name: "photo.jpg", from: "iPhone")])
        let key = BeginOrder.key()
        #expect(key.count == 32 && key.allSatisfy(\.isHexDigit))
        let words = try order.words(key: key)
        #expect(words[0] == "begin" && words[1] == key)
        let told = try value(words[2])
        #expect(told["kind"]?.string == "clone" && told["pull"]?.int == 812 && told["title"] == nil)
        #expect(told["from"]?["private"]?.array?.first?["path"]?.string == ".env")
        #expect(told["start"]?["default"]?.bool == true && told["start"]?["awaits"]?.array?.count == 1)
        let progress = try #require(
            CloneProgress(
                value(
                    #"{"state":"failed","percent":43,"why":"github.com did not answer.","detail":"fatal","order":\#(words[2]),"said":["one","two"]}"#
                )))
        #expect(progress.order == order)
        #expect(progress.said == ["one", "two"] && progress.percent == 43 && progress.state == .failed)
        // What is no order is none, and never the end of the app.
        for none in ["null", "\"clone\"", "7", "[]", "{}"] {
            #expect(CloneProgress(try value(#"{"state":"cloning","order":\#(none)}"#))?.order == nil, "\(none)")
        }
        order.start?.words = String(repeating: "x", count: 70_000)
        #expect(throws: WorkspaceIssue.invalid) { try order.words(key: key) }
    }

    @Test func whatBecameOfAnOrderIsRead() throws {
        let begun = try #require(
            Begun(
                value(
                    #"{"version":1,"key":"k","id":"i","folder":"/a","state":"there","terminal":7,"git":true,"commit":false}"#
                )))
        #expect(begun.there && begun.terminal == 7 && begun.git && !begun.commit)
        #expect(Begun(try value(#"{"id":"i","state":"coming"}"#))?.there == false)
        #expect(Begun(try value(#"{"id":"i","state":"else"}"#)) == nil)
    }

    @Test func aQuestionAloneHoldsNoLineAndOneThatWorksHasItsTime() {
        func request(_ words: String...) -> ProjectRequest { ProjectRequest(args: words, connection: UUID()) }
        for words in [
            ["places"], ["look", "a"], ["check", "/a"], ["left", "/a"], ["coming", "i"], ["turn-look", "7"],
        ] {
            #expect(ProjectRequest(args: words, connection: UUID()).readOnly, "\(words)")
        }
        #expect(request("repositories", "--all").readOnly && request("repositories", "--find", "x").readOnly)
        #expect(!request("repositories", "/a").readOnly && !request("begin", "k", "{}").readOnly)
        #expect(!request("turn", "7", "k", "{}").readOnly)
        #expect(Request.projects(request("turn", "7", "k", "{}")).waitsForGitHub)
        #expect(Request.projects(request("begin", "k", "{}")).waitsForGitHub)
    }
}

/// What turning a conversation without a project into one is asked with, and
/// what is told of it.
@Suite struct TurningIntoAProject {
    @Test func theLookSaysWhichFolderGoesAndWhatStays() throws {
        let look = try #require(
            TurnLook(
                value(
                    """
                    {"version":1,"can":true,"waits":"","kind":"talk","agent":"Claude Code","now":"/Users/x",
                     "own":[{"folder":"/Users/x/foto-adlari","how":"made","git":false},{"folder":"rel"}],
                     "loose":["rename_photos.py"],"ends":["npm run dev"],"goes":"summary","prompt":""}
                    """)))
        #expect(look.can && !look.isShell && look.goes == .summary)
        #expect(look.own.count == 1 && look.own[0].name == "foto-adlari" && look.own[0].parent == "/Users/x")
        #expect(!look.own[0].works && look.project == nil)
        #expect(look.loose == ["rename_photos.py"] && look.ends == ["npm run dev"])
        let its = try #require(
            TurnLook(
                value(
                    #"{"can":false,"waits":"Its agent is at work","kind":"shell","project":{"id":"p","name":"orbit","work":"w"}}"#
                )))
        #expect(!its.can && its.waits == "Its agent is at work" && its.isShell)
        #expect(its.project == "p" && its.projectName == "orbit" && its.work == "w")
        #expect(TurnLook(try value("{}")) == nil)
    }

    @Test func eachWayIsAskedForInItsOwnWords() throws {
        func json(_ to: TurnTo) throws -> ChatValue {
            let words = try to.words(7, key: "k")
            #expect(Array(words[0..<3]) == ["turn", "7", "k"])
            return try value(words[3])
        }
        #expect(try json(.own("/a"))["folder"]?.string == "/a")
        #expect(try json(.new(folder: "/a/b", title: "B")) == value(#"{"to":"new","folder":"/a/b","title":"B"}"#))
        #expect(try json(.project("p")) == value(#"{"to":"project","id":"p"}"#))
        #expect(try json(.project("p", work: "w"))["work"]?.string == "w")
        #expect(try json(.branch("p"))["to"]?.string == "branch")
        let turned = try #require(Turned(value(#"{"state":"trust","terminal":7,"id":"p","with":[8,9]}"#)))
        #expect(turned.asks && turned.with == [8, 9])
        #expect(Turned(try value(#"{"state":"there"}"#)) == nil)
    }

    @Test func aChatTellsOfItsCloneOfFilesItWaitsForAndOfItsFolder() throws {
        let state = ChatState(json: [
            "clone": ["address": "github.com/charm/gum", "folder": "/a/gum", "percent": 43, "waits": ""],
            "wants": [["path": ".env"]], "moved": ["folder": "/a/foto", "left": "a.py", "undo": true], "held": "clone",
        ])
        #expect(state.clone?.repository?.shown == "charm/gum" && state.clone?.percent == 43)
        #expect(state.clone?.waits == nil && state.clone?.stopping == false)
        #expect(state.wants == [".env"])
        #expect(state.moved?.folder == "/a/foto" && state.moved?.undo == true)
        // What it waits for is no sentence of the program's.
        #expect(state.waitsFor == .clone && state.held == nil)
        let paused = ChatState(json: ["held": "You stopped the turn."])
        #expect(paused.waitsFor == nil && paused.held == "You stopped the turn.")
        #expect(ChatState(json: [:]).clone == nil && ChatState(json: [:]).moved == nil)
        let held = try #require(
            ChatItem(json: ["id": "1", "kind": "user", "for": "/a", "changing": ["by": "iPhone"]]))
        #expect(held.written == "/a" && held.changing == "iPhone" && held.awaits.isEmpty)
        let photo = ChatItem(json: ["id": "1", "kind": "user", "awaits": [["name": "photo.jpg", "from": "iPhone"]]])
        #expect(photo?.awaits.map(\.name) == ["photo.jpg"] && photo?.awaits.first?.from == "iPhone")
        #expect(ChatItem(json: ["id": "1", "kind": "ask", "for": "/a"])?.written == nil)
        #expect(ChatState(json: ["then": "terminal"]).becomesTerminal && !ChatState(json: [:]).becomesTerminal)
        let cloned = ChatItem(json: [
            "id": "cloned", "kind": "note", "of": "clone",
            "clone": ["address": "github.com/charm/gum", "folder": "/a/gum"],
        ])
        #expect(cloned?.clone?.folder == "/a/gum" && cloned?.clone?.repository?.shown == "charm/gum")
        #expect(ChatItem(json: ["id": "1", "kind": "note", "text": "It is back."])?.clone == nil)
    }

    /// The question of trust says where its folder is from and what stayed behind of it; of a
    /// computer of before, and of a chat that began in a project, the folder alone.
    @Test func theQuestionOfTrustSaysWhereItsFolderIsFromAndWhatCanBeBrought() throws {
        func asked(_ more: [String: Any]) -> ChatTrust? {
            ChatItem(json: ["id": "t", "kind": "ask", "of": "allow", "trust": true].merging(more) { $1 })?.trust
        }
        let cloned = try #require(
            asked([
                "what": "/a/gum", "folder": "/a/gum", "address": "github.com/charm/gum", "from": "MacBook",
                "root": "/work/gum",
                "private": [
                    ["path": ".env", "size": 812], ["path": "../.ssh/id"], ["path": "web/.env.local", "size": 9],
                ],
            ]))
        #expect(cloned.folder == "/a/gum" && cloned.address == "github.com/charm/gum" && !cloned.isMade)
        #expect(cloned.behind.map(\.path) == [".env", "web/.env.local"])
        #expect(cloned.from == "MacBook" && cloned.root == "/work/gum")
        // Which computer has them, and where, is needed to bring any.
        #expect(asked(["what": "/a", "private": [["path": ".env"]], "from": "MacBook"])?.behind == [])
        let made = try #require(asked(["what": "/a/foto", "folder": "/a/foto", "made": true]))
        #expect(made.isMade && made.address == nil && made.behind.isEmpty)
        #expect(asked(["what": "/a/shop"])?.folder == "/a/shop")
        #expect(asked(["what": "/a, /b", "folders": ["/a", "/b"]]) == nil)
        #expect(ChatItem(json: ["id": "t", "kind": "ask", "of": "allow", "what": "/a"])?.trust == nil)
    }

    /// The files that went with what was written for a clone are told by where they lie there.
    @Test func whatWasWrittenForACloneComesBackWithItsFiles() throws {
        let told = try #require(
            CloneProgress(
                value(
                    """
                    {"state":"failed","why":"stopped","said":["Explain it","And the tests"],
                     "attached":[{"name":"photo.jpg","path":"/a/x/photo.jpg","bytes":9},{"path":"/a/y/log.txt"},{"path":"up"}]}
                    """)))
        #expect(told.said == ["Explain it", "And the tests"] && told.attached.map(\.name) == ["photo.jpg", "log.txt"])
        #expect(told.attached.first?.path == "/a/x/photo.jpg" && told.attached.first?.bytes == 9)
        #expect(told.attached.last?.bytes == nil)
    }
}
