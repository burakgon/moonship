import Foundation
import Testing

@testable import MoonshipBridge

/// The profiles of a computer's browser, as it tells them.
struct BrowserProfilesTests {
    private static let told = """
        {"version":1,"profiles":[
        {"id":"default","name":"Default","agents":{"how":"but","keys":["codex"]}},
        {"id":"private","name":"Private","agents":{"how":"but","keys":[]}},
        {"id":"p1a2b3c4d","name":"Work","colour":9,"agents":{"how":"only","keys":["claude@work"]},"from":"Chrome · Work"},
        {"id":"p1a2b3c4d","name":"Twice"},{"id":"p5e6f7a8b","name":"Shop","agents":{"how":"later","keys":["claude"]}},
        {"id":"p9","name":""},{"name":"No id"}],
        "default":"p5e6f7a8b","projects":{"/work/shop":"p1a2b3c4d","/work/gone":"p00000000"},"opens":{"codex":"private"}}
        """

    @Test func aListIsReadAsFarAsItCanBe() throws {
        let list = try #require(BrowserProfiles(json: Self.told))
        #expect(list.profiles.map(\.name) == ["Default", "Private", "Work", "Shop"])
        #expect(list.profiles.map(\.isOwn) == [false, false, true, true])
        // A colour that only a later Moonship has is one of those here.
        #expect(list.profiles.map(\.colour) == [nil, nil, 1, nil] && list["p1a2b3c4d"]?.from == "Chrome · Work")
        #expect(list.newPages == "p5e6f7a8b" && list.opens == ["codex": "private"] && list.made == nil)
        #expect(BrowserProfiles(json: #"{"profiles":[],"made":"p1"}"#) == nil && BrowserProfiles(json: "no") == nil)
    }

    /// One whose line does not read there is missing too, and keeps its sign-ins.
    @Test func whatAPersonRemovedIsGoneAndNothingElse() throws {
        let before = try #require(BrowserProfiles(json: Self.told))
        #expect(before.removed == nil && before.isGone("p00000000") && !before.isGone("p1a2b3c4d"))
        let says = #"{"profiles":[{"id":"default","name":"Default"}],"removed":["p1a2b3c4d",7]}"#
        let list = try #require(BrowserProfiles(json: says))
        #expect(list.isGone("p1a2b3c4d") && !list.isGone("p5e6f7a8b") && !list.isGone("default"))
    }

    @Test func aNewPageOpensWhereItsProjectDoes() throws {
        let list = try #require(BrowserProfiles(json: Self.told))
        #expect(list.opening(in: "/work/shop") == "p1a2b3c4d")
        // Without a project, and in one without a profile of its own.
        #expect(list.opening(in: nil) == "p5e6f7a8b" && list.opening(in: "/work/notes") == "p5e6f7a8b")
        // One that is no more is none.
        #expect(list.opening(in: "/work/gone") == BrowserProfiles.standard)
    }

    @Test func eachAgentIsLetInOrKeptOut() throws {
        let list = try #require(BrowserProfiles(json: Self.told))
        let (usual, work) = (try #require(list["default"]).agents, try #require(list["p1a2b3c4d"]).agents)
        #expect(!usual.has("codex") && usual.has("claude") && usual.has("one of later"))
        #expect(work.has("claude@work") && !work.has("claude") && !work.has("one of later"))
        // A way of saying it that is not known here lets in no more than is named.
        #expect(try #require(list["p5e6f7a8b"]).agents == .init(later: false, keys: ["claude"]))
        #expect(usual.with("codex", true) == .init() && usual.with("codex", false) == usual)
        #expect(work.with("codex", true).keys == ["claude@work", "codex"] && work.with("claude@work", false).keys == [])
        // Those that are there stay as they are when the later ones change.
        let known = ["claude", "claude@work", "codex"]
        let closed = usual.with(later: false, known: known)
        #expect(closed == .init(later: false, keys: ["claude", "claude@work"]))
        #expect(known.map(closed.has) == known.map(usual.has) && !closed.has("one of later"))
        #expect(closed.with(later: true, known: known) == usual)
    }

    /// What was signed in to before there were profiles stays Default's.
    @Test func eachKeepsItsSignInsApart() throws {
        let computers = try ["5E1F6F0B-6F2F-4C41-9C37-0A8D3E5B7C11", "5E1F6F0B-6F2F-4C41-9C37-0A8D3E5B7C12"].map {
            try #require(UUID(uuidString: $0))
        }
        let stores = computers.flatMap { computer in
            ["default", "p1a2b3c4d", "p5e6f7a8b"].map { BrowserProfiles.store(of: $0, on: computer) }
        }
        #expect(Set(stores).count == stores.count && stores[0] == computers[0] && stores[3] == computers[1])
        // The same after the app was started anew, and after an update of it.
        #expect(stores[1].uuidString == "0D8EBE80-EF6B-878E-980F-39CF355F2024")
    }

    @Test func aChangeIsSaidInTheComputersWords() {
        #expect(Request.browser("list").readsBrowser && !Request.browser("add", "Work").readsBrowser)
        #expect(!Request.profiles(["list"]).readsBrowser)
        guard case .profiles(let words) = Request.browser(.init(later: false, keys: ["codex"]), use: "p1") else {
            Issue.record("another request")
            return
        }
        #expect(words == ["browser", "agents", "p1", "only", "codex"])
    }
}
