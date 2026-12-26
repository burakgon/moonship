import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// MCP Servers: what is asked of which computer to put a server there and to
/// take it away, how it stands there in words, and that its key is in nothing
/// that is kept or said.
@MainActor struct McpServersTests {
    private static let key = "ghp_scripted0123456789"

    /// A computer with a list of servers, which it changes as it is told.
    @MainActor final class Kept {
        let there: ScriptedComputer
        var servers: [String]
        var asked = [[String]]()
        /// What it says of a server that is to go elsewhere: one of 0.46 does not know that.
        var along: String?
        var off = [String]()
        /// Why it refuses what begins with this word.
        var refuses = [String: String]()
        /// What it says of a server that an agent keeps in a list of its own.
        var note = ""
        /// Called as it is asked something, before it answers.
        var hears: (([String]) -> Void)?

        /// `new`: it is of 0.47 or later; `keeps`: it has a list of servers at all.
        init(
            _ name: String, _ servers: [String] = [], along: String? = nil, new: Bool = true, keeps: Bool = true
        ) async throws {
            let profiles = #""profiles":[{"id":"codex","agent":"codex","title":"Codex"}]"#
            let list = """
                {"version":1,"actions":true,"sharedWorkspaces":true,"workspaces":[{"id":"\(ScriptedComputer.id)",\
                "root":"/shop","project":"shop","name":"draw-less","folder":"/shop","branch":"topic","terminals":[1]}],\
                "agents":[],\(profiles)}
                """
            let profile = Profile(name: name, endpoint: .init(host: name.lowercased() + ".invalid", user: "test"))
            there = try await ScriptedComputer(["list": { _ in list }], profile: profile)
            (self.servers, self.along) = (servers, along)
            there.upkeep = { words in
                words.first == "profiles" ? "{\(profiles),\"moonshipUpdates\":\(new),\"mcpServers\":\(keeps)}" : ""
            }
            there.servers = { [weak self] words in self?.answer(words) ?? .failure(.init(why: "gone")) }
        }

        var host: Computer { there.host }
        private var list: String {
            #"{"version":1,"agents":[{"id":"claude"},{"id":"codex"}],"servers":[\#(servers.joined(separator: ","))],"problem":""}"#
        }

        private func answer(_ words: [String]) -> Result<String, ScriptedComputer.Refused> {
            if words != ["list"] { asked.append(words) }
            hears?(words)
            if let why = refuses[words[0]] { return .failure(.init(why: why)) }
            switch words[0] {
            case "carry":
                guard let along else { return .failure(.init(why: McpServers.unknown)) }
                guard words.count == 4 else { return .success(along) }
                let variables = words[3] == "keys" ? #"{\"GITHUB_TOKEN\":\"\#(key)\"}"# : "{}"
                let off = off.map { "\"\($0)\"" }.joined(separator: ",")
                return .success(
                    #"{"version":1,"name":"github","add":"{\"name\":\"github\",\"variables\":\#(variables)}","off":[\#(off)]}"#
                )
            case "add": servers.append(one("github", "uvx github-mcp"))
            case "try":
                servers = servers.map {
                    $0.contains("github") ? one("github", "uvx github-mcp", "works", tools: 2) : $0
                }
            case "remove":
                servers.removeAll { $0.contains(words[1]) }
                return .success(list.dropLast() + #","note":"\#(note)"}"#)
            default: break
            }
            return .success(list)
        }
    }

    static func one(
        _ name: String, _ shown: String, _ state: String = "", tools: Int = 0, why: String = ""
    ) -> String {
        let tools = (0..<tools).map { #"{"name":"tool\#($0)","about":""}"# }.joined(separator: ",")
        return
            #"{"name":"\#(name)","kind":"command","shown":"\#(shown)","revision":3,"state":"\#(state)","why":"\#(why)","tools":[\#(tools)]}"#
    }

    static func along(_ more: String = #""keys":[],"places":[],"own":[],"leads":[]"#) -> String {
        #"{"version":1,"name":"github","revision":3,"address":false,"sure":true,\#(more)}"#
    }

    static let keyed = along(
        #""keys":["GITHUB_TOKEN"],"places":[],"own":[],"leads":[],"program":"/opt/bin/uvx","starts":"uvx""#)
    private static let github = one("github", "uvx github-mcp", "works", tools: 2)

    private func bundle(_ language: String) throws -> Bundle {
        try #require(Bundle.main.path(forResource: language, ofType: "lproj").flatMap(Bundle.init(path:)))
    }

    // MARK: What is asked of whom

    @Test func aServerWithAKeyGoesAfterAYesAndItsKeyIsKeptNowhere() async throws {
        let mac = try await Kept("Mac", [Self.github], along: Self.keyed)
        let luna = try await Kept("Luna")
        defer { for one in [mac, luna] { one.there.stop() } }
        // The second is not on Luna, which would refuse to switch it off there.
        mac.off = ["codex", "pi"]
        let (servers, hosts) = (McpServers(), [mac.host, luna.host])
        var kept = ""
        func look() { dump(servers, to: &kept) }
        luna.hears = { _ in look() }
        mac.hears = { _ in look() }
        await servers.read(hosts)
        #expect(servers.stand("github", on: luna.host, among: hosts) == .missing)

        let question = try #require(await servers.put("github", on: [luna.host], among: hosts))
        // Its key was not asked for yet, and nothing of it is on Luna.
        #expect(mac.asked == [["carry", "github"]] && luna.asked.isEmpty)
        #expect(servers.stand("github", on: luna.host, among: hosts) == .missing)
        #expect(question.source === mac.host && question.along.keys == ["GITHUB_TOKEN"])

        await servers.put(question, keys: true)
        look()
        #expect(mac.asked == [["carry", "github"], ["carry", "github", "3", "keys"]])
        let given = luna.asked.first?.last?.contains(Self.key) == true
        #expect(given && luna.asked.map { $0[0] } == ["add", "use", "try"])
        #expect(luna.asked.dropFirst().map { $0 } == [["use", "github", "codex", "off"], ["try", "github"]])
        let stand = servers.stand("github", on: luna.host, among: hosts)
        #expect(McpWords.line(stand, bundle: try bundle("en")).words == "Works · 2 tools")
        dump(question.along, to: &kept)
        kept += McpWords.message(question, { $0.profile.name }) + McpWords.title(question, { $0.profile.name })
        let holds = kept.contains(Self.key)
        #expect(!holds && kept.contains("GITHUB_TOKEN"))
    }

    @Test func aServerWithoutAnythingToTellGoesAtOnce() async throws {
        let mac = try await Kept("Mac", [Self.github], along: Self.along())
        let luna = try await Kept("Luna")
        defer { for one in [mac, luna] { one.there.stop() } }
        let (servers, hosts) = (McpServers(), [mac.host, luna.host])
        await servers.read(hosts)
        #expect(await servers.put("GitHub", on: [luna.host], among: hosts) == nil)
        #expect(mac.asked == [["carry", "github"], ["carry", "github", "3", "none"]])
        #expect(luna.asked.map { $0[0] } == ["add", "try"] && luna.asked[1] == ["try", "github"])
        #expect(servers.lacking("github", among: hosts).isEmpty)
    }

    /// One of 0.46 cannot give a server to others: the next that has it is
    /// asked, and where none is left it is said whose Moonship is in the way.
    @Test func aComputerThatCannotGiveItIsPassedOver() async throws {
        let old = try await Kept("Old", [Self.github], new: false)
        let mac = try await Kept("Mac", [Self.one("github", "uvx github-mcp")], along: Self.along())
        let luna = try await Kept("Luna")
        defer { for one in [old, mac, luna] { one.there.stop() } }
        let (servers, hosts) = (McpServers(), [mac.host, old.host, luna.host])
        await servers.read(hosts)
        // Where it works goes before where it was not tried yet.
        #expect(servers.sources("github", among: hosts).map(\.profile.name) == ["Old", "Mac"])
        #expect(await servers.put("github", on: [luna.host], among: hosts) == nil)
        #expect(old.asked == [["carry", "github"]] && mac.asked.count == 2 && luna.asked.count == 2)

        let atlas = try await Kept("Atlas")
        defer { atlas.there.stop() }
        let two = [old.host, atlas.host]
        await servers.read(two)
        #expect(await servers.put("github", on: [atlas.host], among: two) == nil)
        let refusal = try #require(servers.refusal("github", on: atlas.host))
        #expect(refusal == .gives(old.host.id) && refusal.updates(on: atlas.host.id) == old.host.id)
        #expect(atlas.asked.isEmpty && servers.stand("github", on: atlas.host, among: two) == .missing)
        let says = McpWords.says(refusal, name: { _ in "Old" }, bundle: try bundle("en"))
        #expect(says == "Old needs a newer Moonship before it can give this to others.")
    }

    @Test func putOnAllAsksOnceForAllThatLackIt() async throws {
        let mac = try await Kept("Mac", [Self.github], along: Self.keyed)
        let (luna, atlas) = (try await Kept("Luna"), try await Kept("Atlas"))
        defer { for one in [mac, luna, atlas] { one.there.stop() } }
        let (servers, hosts) = (McpServers(), [mac.host, luna.host, atlas.host])
        await servers.read(hosts)
        atlas.refuses["add"] = "Moonship could not save your MCP servers."
        let lacking = servers.lacking("github", among: hosts)
        #expect(lacking.map(\.profile.name) == ["Luna", "Atlas"])
        let question = try #require(await servers.put("github", on: lacking, among: hosts))
        await servers.put(question, keys: false)
        #expect(mac.asked == [["carry", "github"], ["carry", "github", "3", "none"]])
        #expect(luna.asked.map { $0[0] } == ["add", "try"] && atlas.asked.map { $0[0] } == ["add"])
        // What one refuses stands with it alone, until the next thing done there.
        #expect(servers.refusal("github", on: luna.host) == nil)
        #expect(
            servers.refusal("github", on: atlas.host)
                == .said("Moonship could not save your MCP servers.", older: false))
        #expect(servers.lacking("github", among: hosts).map(\.profile.name) == ["Atlas"])
        atlas.refuses = [:]
        _ = await servers.put("github", on: [atlas.host], among: hosts)
        #expect(servers.refusal("github", on: atlas.host) == nil)
    }

    @Test func whatIsTakenAwayIsGoneAndARefusalLeavesIt() async throws {
        let (mac, luna) = (try await Kept("Mac", [Self.github]), try await Kept("Luna", [Self.github], new: false))
        defer { for one in [mac, luna] { one.there.stop() } }
        let (servers, hosts) = (McpServers(), [mac.host, luna.host])
        await servers.read(hosts)
        #expect(servers.has("github", beside: mac.host, among: hosts))
        #expect(await servers.remove("github", from: mac.host, among: hosts) == nil)
        #expect(mac.asked == [["remove", "github"]] && !servers.stand("github", on: mac.host, among: hosts).isOn)
        #expect(!servers.has("github", beside: luna.host, among: hosts))
        // One of before may take a phone that came to it directly for a program.
        luna.refuses["remove"] = "A program cannot change your MCP servers."
        #expect(await servers.remove("github", from: luna.host, among: hosts) == nil)
        #expect(servers.stand("github", on: luna.host, among: hosts).isOn)
        #expect(servers.refusal("github", on: luna.host)?.updates(on: luna.host.id) == luna.host.id)
    }

    @Test func whatAnAgentKeepsOfOneThatIsOutOfTheListIsSaid() async throws {
        let (mac, luna) = (try await Kept("Mac", [Self.github]), try await Kept("Luna", [Self.github]))
        defer { for one in [mac, luna] { one.there.stop() } }
        let (servers, hosts) = (McpServers(), [mac.host, luna.host])
        await servers.read(hosts)
        let kept =
            "github is out of your list, but still in ~/.codex/config.toml: Moonship may not write to it."
        (mac.note, luna.note) = (kept, kept)
        // In its row while another computer has it; then no row is left.
        #expect(await servers.remove("github", from: mac.host, among: hosts) == nil)
        #expect(servers.stand("github", on: mac.host, among: hosts) == .missing)
        #expect(servers.refusal("github", on: mac.host) == .said(kept, older: false))
        #expect(await servers.remove("github", from: luna.host, among: hosts) == kept)
        #expect(servers.names(hosts).isEmpty)
    }

    // MARK: The words

    @Test func howAServerStandsIsSaidInWords() throws {
        let (english, turkish) = (try bundle("en"), try bundle("tr"))
        func says(_ stand: McpServers.Stand) -> [String] {
            [english, turkish].map { McpWords.line(stand, bundle: $0).words }
        }
        func there(_ state: McpList.Server.State, _ tools: Int = 0) -> McpServers.Stand {
            .there(McpList.Server(name: "github", shown: "uvx", state: state, why: "Because", tools: tools))
        }
        #expect(says(.goes(.put)) == ["Being put there…", "Ekleniyor…"])
        #expect(says(.goes(.remove)) == ["Being removed…", "Kaldırılıyor…"])
        #expect(says(.goes(.tries)) == ["Being tried…", "Deneniyor…"])
        #expect(says(.older) == ["Needs a newer Moonship", "Moonship’in güncellenmesi gerekiyor"])
        #expect(says(.away) == ["Not connected", "Bağlı değil"] && says(.reading) == ["Reading…", "Okunuyor…"])
        #expect(says(.missing) == ["Not there", "Burada yok"])
        #expect(says(.another("npx gh")) == ["Another one: npx gh", "Başka bir sunucu: npx gh"])
        #expect(says(there(.works, 12)) == ["Works · 12 tools", "Çalışıyor · 12 araç"])
        #expect(says(there(.works, 1)) == ["Works · 1 tool", "Çalışıyor · 1 araç"])
        #expect(says(there(.works)) == ["Works · no tools", "Çalışıyor · araç yok"])
        #expect(says(there(.untried)) == ["Not tried yet", "Henüz denenmedi"])
        #expect(says(there(.signIn)) == ["Needs you to sign in", "Giriş yapmanız gerekiyor"])
        #expect(says(there(.failed)) == ["Failed", "Başarısız"])
        #expect(McpWords.line(there(.failed), bundle: english).why == "Because")
    }

    @Test func whatGoesAlongIsAskedInWords() async throws {
        let (mac, luna) = (try await Kept("Mac"), try await Kept("Luna"))
        defer { for one in [mac, luna] { one.there.stop() } }
        let (english, turkish) = (try bundle("en"), try bundle("tr"))
        func question(_ along: String, _ targets: [Computer]) throws -> McpServers.Question {
            .init(along: try #require(McpAlong(json: along)), source: mac.host, targets: targets)
        }
        let one = try question(Self.keyed, [luna.host])
        let name = { (host: Computer) in host.profile.name }
        #expect(McpWords.title(one, name, bundle: english) == "Put github on Luna?")
        #expect(McpWords.title(one, name, bundle: turkish) == "Luna bilgisayarına github eklensin mi?")
        let several = McpWords.title(try question(Self.keyed, [mac.host, luna.host]), name, bundle: turkish)
        #expect(several.hasSuffix(" bilgisayarlarına github eklensin mi?"))
        let english2 = McpWords.message(one, name, bundle: english).components(separatedBy: "\n")
        #expect(english2.count == 2 && english2[0].hasPrefix("It has a key, GITHUB_TOKEN. It goes there over"))
        #expect(english2[1] == "There it starts as uvx: /opt/bin/uvx is a place on Mac.")
        let more = Self.along(#""keys":[""],"places":["/notes"],"own":["HOME"],"leads":["localhost"]"#)
        let lines = McpWords.message(try question(more, [luna.host]), name, bundle: turkish).components(
            separatedBy: "\n")
        #expect(lines.count == 4 && lines[0].hasPrefix("Bir anahtarı var: komutunda bir anahtar. Oraya "))
        #expect(lines[1] == "/notes: Mac bilgisayarında. Öteki bilgisayar kendisindeki aynı yere bakar.")
        #expect(lines[2] == "HOME, her bilgisayarda o bilgisayarın kendisidir.")
        #expect(lines[3] == "localhost, Mac bilgisayarına götürür ve yalnızca aynı ağdayken ulaşılır.")
    }
}
