import Foundation
import MoonshipLink
import Synchronization
import Testing

@testable import MoonshipBridge

/// What a phone and a computer tell each other about who the phone is and what
/// it reaches through that computer.
@Suite struct PhoneNetworkTests {
    private let id = "0123456789abcdef0123456789abcdef"
    private let studio = "00112233445566778899aabbccddeeff"

    private var phone: NetworkQuestion.Phone {
        .init(
            id: id, name: "Ada’s iPhone", model: "iPhone 17 Pro", kind: .phone, system: "iOS 27.3", app: "0.42.4",
            key: "ssh-ed25519 AAAA", direct: "BAUG")
    }

    private func object(_ value: some Encodable) throws -> NSDictionary {
        try #require(JSONSerialization.jsonObject(with: JSONEncoder().encode(value)) as? NSDictionary)
    }

    private func read(_ json: String) throws -> NetworkAnswer { try NetworkAnswer(reading: Data(json.utf8)) }

    /// An answer with these members after the computer's own.
    private func answer(_ members: String) -> String {
        #"{"network":1,"revision":41,"here":{"id":"\#(id)","name":"MacBook Pro","kind":"laptop","#
            + #""system":"macOS","moonship":"0.42.4"}\#(members.isEmpty ? "" : "," + members)}"#
    }
    private let you = #""you":{"name":"iPhone 17 Pro","all":true}"#

    // MARK: The question

    @Test func thePhoneSaysWhoItIsAndNothingElseWhereNothingIsToChange() throws {
        let told = try object(NetworkQuestion(phone))
        #expect(
            told == [
                "network": 1,
                "phone": [
                    "id": id, "name": "Ada’s iPhone", "model": "iPhone 17 Pro", "kind": "phone",
                    "system": "iOS 27.3", "app": "0.42.4", "key": "ssh-ed25519 AAAA", "direct": "BAUG",
                ],
            ])
    }

    @Test func everythingAPersonCanPressIsAWordOfItsOwn() throws {
        let question = NetworkQuestion(
            phone,
            [
                .use(["studio", "mac-mini"]), .useAll, .leave(["studio"]), .name("Ada’s iPhone"),
                .answer(7, yes: true), .answer(8, yes: false), .join,
            ])
        let asked = try #require(object(question)["do"] as? NSArray)
        #expect(
            asked == [
                ["use": ["studio", "mac-mini"]], ["use": "all"], ["leave": ["studio"]], ["name": "Ada’s iPhone"],
                ["answer": 7, "yes": true], ["answer": 8, "yes": false], ["join": true],
            ])
    }

    // MARK: The answer

    @Test func theComputersOfAnotherOneAreReadWithHowTheyStand() throws {
        let told = try read(
            answer(
                you + #"""
                    ,"computers":[
                    {"name":"studio","id":"\#(studio)","title":"Studio","kind":"desktop","system":"Linux",
                     "moonship":"0.42.3","state":"online","why":"","yours":true},
                    {"name":"mac-mini","title":"mac-mini","kind":"server","system":"macOS","moonship":"","state":"away",
                     "why":"It does not answer."},
                    {"name":"pc","state":"off"}],"failed":[{"what":"use","computer":"pc","why":"It was removed."}]
                    """#))
        #expect(told.revision == 41 && told.here.name == "MacBook Pro" && told.here.kind == .laptop)
        #expect(told.here.id == Data(digits: id) && told.here.moonship == "0.42.4")
        let known = try #require(told.known)
        #expect(known.you.name == "iPhone 17 Pro" && known.you.all)
        #expect(known.computers.map(\.name) == ["studio", "mac-mini", "pc"])
        #expect(known.computers.map(\.title) == ["Studio", "mac-mini", "pc"])
        #expect(known.computers.map(\.standing) == [.online, .away, .off])
        #expect(known.computers.map(\.kind) == [.desktop, .server, .desktop])
        #expect(known.computers.map(\.yours) == [true, false, false])
        // One that was never reached has no installation yet.
        #expect(known.computers.map(\.installation) == [Data(digits: studio), nil, nil])
        #expect(known.computers[1].why == "It does not answer.")
        #expect(told.failed.map(\.why) == ["It was removed."] && told.asks.isEmpty)
    }

    /// A later computer says more, and other words: the rest still holds.
    @Test func whatThisAppDoesNotKnowIsReadPast() throws {
        let told = try read(
            answer(
                #"""
                "weather":{"sun":1},"you":{"name":"iPhone","all":"soon","more":[1]},
                "computers":[{"name":"studio","kind":"toaster","state":"asleep","id":"12","yours":1,"later":{}},
                 {"name":"two words"},{"title":"no name"},7,{"name":"studio","title":"Another"},{"name":"pc"}],
                "asks":"none","failed":[{"what":"use"},{"why":"Why."}]
                """#))
        let known = try #require(told.known)
        #expect(!known.you.all && known.computers.map(\.title) == ["studio", "pc"])
        let studio = known.computers[0]
        #expect(studio.kind == .desktop && studio.standing == .away && studio.installation == nil && !studio.yours)
        #expect(told.asks.isEmpty && told.failed.map(\.why) == ["Why."])
    }

    /// The phone was removed there and can still sign in: that is no list
    /// without computers, and no phone that has them all.
    @Test func aPhoneThatWasRemovedIsToldApartFromOneThatHasNothing() throws {
        #expect(try read(answer("")).known == nil)
        #expect(try read(answer(you + #","computers":[]"#)).known?.computers.isEmpty == true)
        for half in [
            you, #""computers":[]"#, you + #","computers":null"#, you + #","computers":{}"#, #""you":7,"computers":[]"#,
        ] {
            #expect(throws: BridgeFailure.malformed, "\(half)") { try read(answer(half)) }
        }
    }

    @Test func whatIsNoAnswerIsNeverTakenForOne() throws {
        for json in [
            "", "[]", "{}", #"{"network":0,"revision":1,"here":{"name":"a"}}"#, #"{"network":1,"here":{"name":"a"}}"#,
            #"{"network":1,"revision":-1,"here":{"name":"a"}}"#, #"{"network":1,"revision":1}"#,
            #"{"network":1,"revision":1,"here":{"name":" "}}"#,
        ] {
            #expect(throws: BridgeFailure.malformed, "\(json)") { try read(json) }
        }
        let long = answer(#""more":"\#(String(repeating: "a", count: NetworkAnswer.limit))""#)
        #expect(throws: BridgeFailure.malformed) { try read(long) }
    }

    /// A person says yes to what stands there: an ask that cannot be read
    /// whole, or says of no phone what it is about, is not shown.
    @Test func whatAnAgentAsksForNamesThePhoneAndWhetherItIsThisOne() throws {
        let told = try read(
            answer(
                you + #"""
                    ,"computers":[],"asks":[
                    {"id":7,"by":"Claude Code","project":"moonship","phone":"iPhone 17 Pro","you":true,
                     "adds":["studio","mac-mini"],"leaves":[]},
                    {"id":8,"by":"Codex","project":"atlas","phone":"Pixel 10","leaves":["pc"]},
                    {"id":9,"by":"Codex","project":"atlas","phone":"Pixel 10","adds":[],"leaves":[],"all":false},
                    {"id":12,"by":"Codex","project":"atlas","phone":"Pixel 10","adds":[],"leaves":[],"all":true},
                    {"id":10,"by":"Codex","project":"atlas","phone":"Pixel 10","adds":["pc",4]},
                    {"id":11,"by":"Codex","project":"atlas","adds":["pc"]},
                    {"by":"Codex","project":"atlas","phone":"Pixel 10","adds":["pc"]}]
                    """#))
        #expect(told.asks.map(\.id) == [7, 8, 12] && told.asks.map(\.all) == [false, false, true])
        #expect(told.asks.map(\.you) == [true, false, false])
        #expect(told.asks.map(\.phone) == ["iPhone 17 Pro", "Pixel 10", "Pixel 10"])
        #expect(told.asks[0].adds == ["studio", "mac-mini"] && told.asks[1].leaves == ["pc"])
        #expect(told.asks[0].by == "Claude Code" && told.asks[0].project == "moonship")
    }

    /// Names come from elsewhere and stand in a question a person answers.
    @Test func aNameCannotTurnTheLineItStandsIn() throws {
        let told = try read(answer(#""you":{"name":"  i\u202ePhone\n17 "},"computers":[]"#))
        #expect(told.known?.you.name == "iPhone17")
    }

    /// Over SSH an account's shell can say something before the answer.
    @Test func theAnswerIsFoundBehindWhatAShellSaid() throws {
        let message = try LinkMessage.encode(["a": 1])
        for said in ["", "Welcome aboard, ada\n", "\0\0\0"] {
            #expect(try LinkMessage.written(Data(said.utf8) + message) == Data(#"{"a":1}"#.utf8), "\(said)")
        }
        #expect(try LinkMessage.written(Data([0, 0, 0, 2]) + Data("[]".utf8)) == Data("[]".utf8))
        for cut in [Data(), Data(message.dropLast()), message + Data("bye".utf8), Data("moonship: no".utf8)] {
            #expect(throws: BridgeFailure.malformed) { try LinkMessage.written(cut) }
        }
    }

    // MARK: The examples that the computer's own tests hold it to

    private func example(_ name: String) throws -> Data {
        var file = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { file.deleteLastPathComponent() }
        file.append(path: "crates/moonship/tests/network/\(name).json")
        return try Data(contentsOf: file)
    }

    @Test func theQuestionIsWrittenAsTheComputerReadsIt() throws {
        let read = try #require(JSONSerialization.jsonObject(with: example("phone")) as? NSDictionary)
        let phone = try #require(read["phone"] as? [String: String])
        func told(_ key: String) throws -> String { try #require(phone[key]) }
        let given = try #require((read["do"] as? [[String: Any]])?.compactMap { $0["name"] as? String }.first)
        let question = NetworkQuestion(
            .init(
                id: try told("id"), name: try told("name"), model: try told("model"), kind: .phone,
                system: try told("system"), app: try told("app"), key: try told("key"), direct: try told("direct"),
                link: try told("link")),
            [
                .use(["studio", "mac-mini"]), .useAll, .leave(["studio"]), .name(given), .answer(7, yes: true), .join,
            ])
        #expect(try object(question) == read)
    }

    /// Connect Again: known there once more, and with it what the phone still
    /// has through that computer.
    @Test func oneThatWasRemovedComesBackWithWhatItHad() throws {
        let read = try #require(JSONSerialization.jsonObject(with: example("phone-again")) as? NSDictionary)
        let named = try #require((read["do"] as? [[String: Any]])?.last?["use"] as? [String])
        let asked = try object(NetworkQuestion(phone, [.join, .use(named)]))
        #expect(asked["do"] as? NSArray == read["do"] as? NSArray)
        // A person took the computer from the phone: it is to forget the phone.
        let gone = try #require(JSONSerialization.jsonObject(with: example("phone-forget")) as? NSDictionary)
        #expect(try object(NetworkQuestion(phone, [.forget]))["do"] as? NSArray == gone["do"] as? NSArray)
    }

    @Test func everyAnswerThatTheComputerGivesIsRead() throws {
        let whole = try NetworkAnswer(reading: example("answer"))
        #expect(whole.revision == 1_798_227_000_041 && whole.here.kind == .laptop && whole.known?.you.all == true)
        #expect(whole.known?.computers.map(\.name) == ["studio", "mac-mini", "attic"])
        #expect(whole.known?.computers.map(\.standing) == [.online, .away, .off])
        #expect(whole.known?.computers.map(\.yours) == [true, true, false])
        #expect(whole.known?.computers.map { $0.installation?.count } == [16, 16, nil])
        #expect(whole.asks.map(\.phone) == ["Pixel 10"] && whole.asks.map(\.you) == [false])
        let way = try #require(whole.here.link)
        #expect(way.at == ["192.0.2.1:47762", "[2001:db8::7]:47762"] && way.names == ["macbook-pro.local:47762"])
        #expect(way.relay == "https://relay.example")
        let alone = try NetworkAnswer(reading: example("answer-alone"))
        #expect(alone.known?.computers.isEmpty == true && alone.here.link == nil)
        let removed = try NetworkAnswer(reading: example("answer-removed"))
        #expect(removed.known == nil && removed.here.name == "MacBook Pro")
        let failed = try NetworkAnswer(reading: example("answer-failed"))
        #expect(failed.failed.map(\.computer) == ["attic"] && failed.failed.allSatisfy { !$0.why.isEmpty })
        // Of a Moonship to come: what it says in words of today still holds.
        let later = try NetworkAnswer(reading: example("answer-later"))
        #expect(later.here.kind == .desktop && later.known?.computers.map(\.kind) == [.desktop])
        #expect(later.known?.computers.map(\.standing) == [.away])
        #expect(later.known?.computers.map(\.yours) == [true] && later.asks.map(\.leaves) == [["studio"]])
    }

    @Test func theListAndTheWaysAreThoseOfTheComputersExamples() throws {
        #expect(try ProjectCatalog(reading: example("list")).network == 1_798_227_000_041)
        let servers = try JSONDecoder().decode([DevelopmentServer].self, from: example("servers"))
        #expect(servers.map(\.port) == [5173, 8000] && servers.allSatisfy(\.valid))
        for (name, purpose) in [
            ("terminal", ThroughRequest.Purpose.terminal), ("files", .files), ("servers", .servers),
            ("web", .web(5173)), ("reach", .reach(try FarPlace("wiki.acme.example", 8443))),
        ] {
            let read = try JSONSerialization.jsonObject(with: example("through-" + name)) as? NSDictionary
            #expect(try object(ThroughRequest("studio", purpose)) == read)
        }
    }

    // MARK: The way through

    @Test func eachWayThroughIsNamedInItsOpeningAndInItsCommand() throws {
        for (purpose, opening, words) in [
            (ThroughRequest.Purpose.terminal, ["computer": "studio", "what": "terminal"] as NSDictionary, ""),
            (.files, ["computer": "studio", "what": "files"], " files"),
            (.servers, ["computer": "studio", "what": "servers"], " servers"),
            (.web(5173), ["computer": "studio", "what": "web", "port": 5173], " web 5173"),
            (
                .reach(try FarPlace("wiki.acme.example", 8443)),
                ["computer": "studio", "what": "reach", "host": "wiki.acme.example", "port": 8443],
                " reach wiki.acme.example 8443"
            ),
        ] {
            let request = try ThroughRequest("studio", purpose)
            #expect(try object(request) == opening)
            let tool = DesktopTool.through(request, phone: id)
            #expect(tool.arguments == "bridge through studio\(words) --phone \(id)")
            #expect(tool.command.hasSuffix(" moonship " + tool.arguments))
        }
        #expect(DesktopTool.network.arguments == "network phone")
        #expect(throws: LinkFailure.invalid) { try ThroughRequest("studio", .web(0)) }
        for host in ["", "-oProxyCommand=x", "a b", "a;b", "$(a)", "a/b", String(repeating: "a", count: 254)] {
            #expect(throws: LinkFailure.invalid) { try FarPlace(host, 80) }
        }
        #expect(throws: LinkFailure.invalid) { try FarPlace("wiki.acme.example", 0) }
    }

    /// A person's requests alone are judged by whoever asks: said of what
    /// serves this phone, and of nothing else that runs there.
    @Test func theFarEndIsToldThatThisPhoneJudgesWhatIsAPersons() throws {
        let bridge = DesktopTool.bridge.command
        #expect(bridge.hasPrefix("exec /usr/bin/env MOONSHIP_BRIDGE_GATES=5 /bin/sh -c 'for p in /Applications/"))
        #expect(bridge.hasSuffix(" moonship bridge serve"))
        let through = DesktopTool.through(try ThroughRequest("studio", .terminal), phone: id)
        for other in [DesktopTool.network, through] {
            #expect(other.command.hasPrefix("exec /bin/sh -c 'for p in /Applications/"))
        }
    }

    /// The name goes into a command: one that no computer can be kept under
    /// is none, whoever told it.
    @Test func onlyANameOfAComputerGoesIntoACommand() throws {
        for name in ["studio", "mac-mini", "Pc_2.home", "7", String(repeating: "a", count: 48)] {
            #expect(try ThroughRequest(name, .terminal).computer == name)
        }
        for name in [
            "", "-v", ".a", "a b", "a;b", "$(id)", "a'b", "a\\b", "a\nb", "stüdyo", "é",
            String(repeating: "a", count: 49),
        ] {
            #expect(throws: LinkFailure.invalid, "\(name)") { try ThroughRequest(name, .terminal) }
        }
        for phone in ["", "x", String(repeating: "g", count: 32), id.uppercased(), id + "0"] {
            #expect(!NetworkQuestion.Phone.isID(phone), "\(phone)")
        }
        #expect(NetworkQuestion.Phone.isID(id))
    }

    @Test func aRefusalIsTheLastSentenceThatWasSaid() {
        #expect(WayRefused("moonship: studio is not connected.\n").why == "studio is not connected.")
        #expect(WayRefused("motd\n\nstudio is not connected.\n\n").why == "studio is not connected.")
        #expect(WayRefused(" \n").why.isEmpty && WayRefused("").errorDescription == nil)
        #expect(WayRefused(String(repeating: "a", count: 900)).why.count == 400)
    }

    private struct Said: BridgePipe {
        let output: AsyncThrowingStream<SSHOutput, Error>
        init(_ all: [SSHOutput]) {
            output = AsyncThrowingStream { said in
                for one in all { said.yield(one) }
                said.finish()
            }
        }
        func write(_ data: Data) {}
        func close() {}
    }

    private final class Silent: BridgePipe {
        let output = AsyncThrowingStream<SSHOutput, Error>.makeStream().stream
        let closed = Mutex(false)
        func write(_ data: Data) {}
        func close() { closed.withLock { $0 = true } }
    }

    /// Through another computer a refusal is that one's sentence, and not a
    /// fault of the Moonship that was meant.
    @Test @MainActor func aWayThatIsRefusedSaysWhy() async {
        let said = Said([
            .stderr(Data("moonship: studio is ".utf8)), .stderr(Data("not connected.\n".utf8)), .status(1),
        ])
        await #expect(throws: WayRefused("studio is not connected.")) {
            try await ThroughPipe.answering(said, within: .seconds(5))
        }
        await #expect(throws: WayRefused("")) { try await ThroughPipe.answering(Said([]), within: .seconds(5)) }
        // A shell that speaks first is no answer.
        let later = Said([.bytes(Data("hello\n".utf8)), .stderr(Data("moonship: no.".utf8)), .status(1)])
        await #expect(throws: WayRefused("no.")) {
            let pipe = try await ThroughPipe.answering(later, within: .seconds(5))
            try await Bridge(pipe).run(pipe, device: nil, keeper: nil) { _ in }
        }
        let own = Said([.stderr(Data("moonship: not found".utf8)), .status(127)])
        await #expect(throws: BridgeFailure.remote("moonship: not found")) {
            try await Bridge(send: { _ in }, stop: {}).run(own, device: nil, keeper: nil) { _ in }
        }
    }

    /// One that neither answers nor says why does not hold anybody.
    @Test func aWayThatStaysSilentEnds() async {
        let silent = Silent()
        await #expect(throws: BridgeFailure.timeout) {
            try await ThroughPipe.answering(silent, within: .milliseconds(50))
        }
        #expect(silent.closed.withLock { $0 })
    }

    /// What was read to know that it answers is the start of the greeting:
    /// whoever runs the pipe has it before everything else.
    @Test @MainActor func whatWasReadOfAWayIsNotLost() async throws {
        let greeting = Data("MOONBR01".utf8) + Data(0..<28)
        let said = Said([.stderr(Data("motd\n".utf8)), .bytes(greeting.prefix(9)), .bytes(greeting.dropFirst(9))])
        let pipe = try await ThroughPipe.answering(said, within: .seconds(5))
        #expect(pipe.begun == greeting.prefix(9))
        var greeted = false
        _ = try? await Bridge(pipe).run(pipe, device: nil, keeper: nil) { _ in greeted = true }
        #expect(greeted)
    }
}
