import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// Updates: what is asked of which computer, what an older Moonship is brought
/// up to date by, what is said while a computer is away by it, and the words.
@MainActor struct UpdatesTests {
    /// A computer that tells its versions; its Moonship is that, or older.
    private func scripted(_ name: String, tellsMoonship: Bool = true) async throws -> ScriptedComputer {
        let profiles = #""profiles":[{"id":"codex","agent":"codex","title":"Codex"}]"#
        let list = """
            {"version":1,"actions":true,"sharedWorkspaces":true,"workspaces":[{"id":"\(ScriptedComputer.id)",\
            "root":"/shop","project":"shop","name":"draw-less","folder":"/shop","branch":"topic","terminals":[1]}],\
            "agents":[],\(profiles)}
            """
        let profile = Profile(name: name, endpoint: .init(host: name.lowercased() + ".invalid", user: "test"))
        let there = try await ScriptedComputer(["list": { _ in list }], profile: profile)
        there.upkeep = { words in
            switch words.first {
            case "profiles":
                """
                {\(profiles),"agentVersions":true,"agentUpdates":true,"moonshipUpdates":\(tellsMoonship)}
                """
            case "moonship": "0.40.0"
            case "version": Self.told(words[1], "0.178.0", "0.179.0")
            default: ""
            }
        }
        return there
    }

    private static func told(_ of: String, _ installed: String, _ newest: String) -> String {
        """
        {"profile":"\(of)","program":"/bin/\(of)","installed":"\(installed)","newest":"\(newest)",\
        "state":"\(installed == newest ? "current" : "behind")","runs":true}
        """
    }

    private func reading(_ installed: String, _ newest: String, program: String = "codex") -> VersionReading {
        VersionReading(
            program: program, installed: installed, newest: newest, state: installed == newest ? .current : .behind,
            runs: true)
    }

    private func stand(_ can: UpdateAbility, _ readings: [String: VersionReading]) -> Updates.Told {
        Updates.Told(
            can: can, profiles: [AgentProfile(id: "codex", agent: "codex", title: "Codex")], readings: readings)
    }

    private let all = UpdateAbility(versions: true, agents: true, moonship: true)

    // MARK: What is asked of whom

    @Test func aComputerIsAskedForItsMoonshipFirstAndForItsAgentsAfterIt() async throws {
        let there = try await scripted("Studio")
        defer { there.stop() }
        let (host, updates) = (there.host, Updates())
        var asked = [[String]]()
        let answers = there.upkeep
        there.upkeep = { words in
            guard words.first == "updates" else { return answers?(words) ?? nil }
            asked.append(words)
            return """
                [{"id":3,"kind":"moonship","profile":"moonship","to":"0.179.0","state":"runs","terminal":4},
                {"id":4,"kind":"update","profile":"codex","title":"Codex","state":"queued"}]
                """
        }
        await updates.read(host)
        #expect(updates.things(on: host, among: [host]).map(\.id) == ["moonship", "codex"])
        #expect(updates.needs([host]) == 2 && updates.underWay([host]) == 0)
        let offered = updates.offered([host])
        #expect(await updates.start(offered, among: [host]) == [])
        let kinds = asked.first?.dropFirst(2).map { $0.contains(#""kind":"moonship""#) ? "moonship" : "agent" }
        #expect(asked.count == 1 && asked[0][1] == "start" && kinds == ["moonship", "agent"])
        // How they stand is in the answer: nothing more is offered of them, and nobody is needed.
        #expect(updates.underWay([host]) == 2 && updates.offered([host]).isEmpty && updates.needs([host]) == 0)
        // One that is refused says why, in the phone's words.
        there.upkeep = { $0.first == "updates" ? nil : "" }
        let share = Updates.Share(host: host, thing: updates.things(on: host, among: [host])[1])
        let kept = Updates.Kept(entry: try #require(share.thing.entry), keeper: host)
        let why = await updates.tell("out", share, kept)
        #expect(why == ChatWords.sentences("It is over already."))
    }

    /// A Moonship of before is brought up to date by a computer that leads
    /// there and can do it; else by its own command.
    @Test func anOlderMoonshipIsUpdatedByWayOfOneThatLeadsThere() async throws {
        let fleet = Fleet(windows: ProfileWindows())
        defer { fleet.shutdown() }
        func add(_ name: String) -> Computer {
            var profile = Profile(name: name, endpoint: .init(host: name.lowercased() + ".invalid", user: "test"))
            profile.installation = ScriptedNetwork.installation(of: name)
            let host = fleet.add(profile)
            host.bridge = Bridge(ScriptedNetwork.StillPipe())
            host.state = .online
            return host
        }
        let (mac, luna, atlas) = (add("Mac"), add("Luna"), add("Atlas"))
        // The Mac calls Luna by another name than this phone does, and knows nothing of Atlas.
        let row = ScriptedNetwork.Row("Luna", yours: true)
        let script = ScriptedNetwork([row])
        script.name = "Mac"
        script.rows[0].name = "luna-pc"
        mac.neighbours.script = script
        try await mac.neighbours.tell(on: mac)
        let hosts = [mac, luna, atlas]
        let updates = Updates()
        updates.stand(stand(all, ["moonship": reading("99.1.0", "99.2.0"), "codex": reading("1.0", "1.1")]), on: mac)
        let older = UpdateAbility(versions: true, agents: true)
        updates.stand(
            stand(older, ["moonship": VersionReading(installed: "0.42.5"), "codex": reading("1.1", "1.1")]), on: luna)
        // One that cannot even update its agents says which of them are behind.
        let first = UpdateAbility(versions: true)
        updates.stand(stand(first, ["moonship": VersionReading(), "codex": reading("1.0", "1.1")]), on: atlas)
        let offered = updates.offered(hosts)
        let names = offered.map { $0.host.profile.name + " " + $0.thing.id }
        #expect(names == ["Mac moonship", "Mac codex", "Luna moonship", "Atlas moonship"])
        // The newest any of them told of is what each is to get.
        #expect(offered[2].thing.reading.newest == "99.2.0" && updates.needs(hosts) == 5)
        let plan = updates.plan(offered, among: hosts)
        #expect(plan.moonships == 3 && plan.agents == 1 && plan.byHand == [atlas.id] && plan.orders.count == 1)
        let orders = try #require(plan.orders[mac.id])
        #expect(orders.map(\.kind) == [.moonship, .moonship, .update] && orders.map(\.on) == ["", "luna-pc", ""])
        #expect(orders[1].title == "Luna")
        // How it goes stands in the Mac's list, and on Luna's card.
        mac.layout.updates = [
            UpdateEntry(id: 8, kind: .moonship, profiles: ["moonship"], to: "99.2.0", on: "luna-pc", state: .runs),
            UpdateEntry(id: 9, kind: .moonship, profiles: ["moonship"], title: "vega", on: "vega", state: .queued),
        ]
        let kept = updates.kept(moonshipOf: luna, among: hosts)
        #expect(kept?.entry.id == 8 && kept?.keeper === mac)
        #expect(updates.things(on: mac, among: hosts).map(\.elsewhere) == [nil, "vega", nil])
        #expect(updates.underWay(hosts) == 2)
        // One that is away has nothing that can be done now.
        atlas.state = .stopped("")
        #expect(!updates.offered(hosts).contains { $0.host === atlas })
    }

    // MARK: Moonship's own command

    @Test func whereNobodyLeadsItsOwnCommandRunsThereAndTheVersionTellsHowItWent() async throws {
        let there = try await scripted("Atlas", tellsMoonship: false)
        defer { there.stop() }
        let (host, updates) = (there.host, Updates())
        await updates.read(host)
        let share = try #require(updates.offered([host]).first)
        #expect(share.thing.isMoonship && share.thing.reading.installed == "0.40.0")
        _ = await updates.start([share], among: [host])
        #expect(there.opened == [["moonship", "update"]] && host.selected != 100)
        #expect(updates.kept(moonshipOf: host, among: [host])?.entry.state == .runs)
        updates.follow([host])
        #expect(host.renews && !updates.news(of: host).ended)
        // It ended, and the version is the one of before: its Terminal tells why.
        var facts = Facts(id: 100)
        facts.exitStatus = 1
        host.facts[100] = facts
        #expect(updates.news(of: host).ended)
        updates.follow([host])
        let failed = { updates.kept(moonshipOf: host, among: [host])?.entry }
        try await there.until { failed()?.state == .failed("") }
        #expect(failed()?.terminal == 100 && there.closed.isEmpty)
        let thing = try #require(updates.things(on: host, among: [host]).first)
        #expect(UpdateDeed.offered(thing, takes: true) == [.again, .terminal])
        // Tried again, it goes through: both Terminals are closed, and all is read anew.
        let again = try #require(updates.kept(moonshipOf: host, among: [host]))
        #expect(await updates.tell("again", share, again) == nil && there.opened.count == 2)
        let answers = there.upkeep
        there.upkeep = { $0.first == "moonship" ? "99.0.0" : answers?($0) ?? nil }
        updates.follow([host])
        host.facts[101] = facts
        updates.follow([host])
        try await there.until { failed()?.state == .done && there.closed.count == 2 }
        #expect(failed()?.to == "99.0.0" && there.closed == [[100], [101]])
        try await there.until { updates.moonship(on: host)?.state == .current }
        updates.tidy([host])
        #expect(updates.kept(moonshipOf: host, among: [host]) == nil && updates.needs([host]) == 1)
    }

    // MARK: By itself

    private func itself(_ moonship: String, _ agents: String) -> String {
        #"{"moonship":"\#(moonship)","agents":"\#(agents)"}"#
    }

    @Test func oneSwitchHasAComputerBringAllOfItByItselfAndGoesBackWhereItIsRefused() async throws {
        let there = try await scripted("Studio")
        defer { there.stop() }
        let (host, updates) = (there.host, Updates())
        await updates.read(host)
        // One that does nothing of itself has no switch.
        #expect(updates.byItself(host) == nil && updates.needs([host]) == 2)
        host.projects.byItself = ByItself(moonship: .check, agents: .off)
        var asked = [[String]]()
        var shown = [Bool?]()
        var now = ["moonship": "check", "agents": "off"]
        there.upkeep = { words in
            asked.append(words)
            shown.append(updates.byItself(host)?.on)
            guard words.count == 4 else { return nil }
            now[words[2]] = words[3]
            return self.itself(now["moonship"] ?? "", now["agents"] ?? "")
        }
        #expect(await updates.bring(byItself: true, on: host) == nil)
        #expect(asked == ["moonship", "agents"].map { ["updates", "by-itself", $0, "install"] })
        // It moved with the press, and stays as the computer has it.
        #expect(shown == [true, true] && updates.byItself(host)?.on == true)
        // What comes by itself is there for who does not want to wait, and counts for nobody.
        #expect(updates.needs([host]) == 0 && updates.offered([host]).isEmpty)
        let things = updates.things(on: host, among: [host])
        #expect(things.count == 2 && things.allSatisfy { updates.takes($0, on: host) })
        #expect(updates.goByThemselves([host]))
        // Off, it tells of new ones: both words, whatever each was before.
        asked = []
        #expect(await updates.bring(byItself: false, on: host) == nil)
        #expect(asked == ["moonship", "agents"].map { ["updates", "by-itself", $0, "check"] })
        #expect(updates.needs([host]) == 2 && !updates.goByThemselves([host]))
        // Refused at the second word, it shows what holds there, and says why.
        there.upkeep = { $0[2] == "moonship" ? self.itself("install", "check") : nil }
        let why = await updates.bring(byItself: true, on: host)
        #expect(why == ChatWords.sentences("It is over already."))
        #expect(updates.byItself(host) == ByItself(moonship: .install, agents: .check))
        #expect(updates.needs([host]) == 1 && updates.offered([host]).map(\.thing.id) == ["codex"])
    }

    @Test func whatCameByItselfStaysAndWhatIsDoneByAPressIsPutAway() async throws {
        let there = try await scripted("Studio")
        defer { there.stop() }
        let (host, updates) = (there.host, Updates())
        await updates.read(host)
        var away = [[String]]()
        there.upkeep = { words in
            away.append(words)
            return "[]"
        }
        host.layout.updates = [
            UpdateEntry(id: 5, profiles: ["codex"], state: .done, byItself: true),
            UpdateEntry(id: 6, kind: .moonship, profiles: ["moonship"], state: .done),
        ]
        updates.tidy([host])
        try await there.until { !away.isEmpty }
        #expect(away == [["updates", "away", "6"]])
    }

    // MARK: What Moonship gives to agents

    @Test func onePressSetsMoonshipUpInTheAgentsOfAComputer() async throws {
        let there = try await scripted("Studio")
        defer { there.stop() }
        let (host, updates) = (there.host, Updates())
        await updates.read(host)
        host.projects.agentSetup = MoonshipSetup(said: nil, rows: [.init("claude", .never), .init("codex", .never)])
        var asked = [[String]]()
        there.upkeep = { words in
            asked.append(words)
            return """
                {"agentSetup":{"later":true,"said":"yes","profiles":[{"id":"claude","state":"set"},\
                {"id":"codex","state":"gone"}]},"files":[]}
                """
        }
        #expect(await updates.setUp(host) == nil && asked == [["setup", "yes", "later"]])
        #expect(host.projects.agentSetup?.said == true && host.projects.agentSetup?.ids(.gone) == ["codex"])
        // The yes was said: one that lacks it is asked for by itself.
        asked = []
        #expect(await updates.setUp(host) == nil && asked == [["setup", "put", "codex"]])
        there.upkeep = { _ in nil }
        #expect(await updates.setUp(host) == ChatWords.sentences("It is over already."))
        // A Moonship of before that was refused once is to be updated first.
        #expect(updates.setsUp(host))
    }

    // MARK: Away by it

    @Test func aComputerIsBeingUpdatedForAsLongAsThatMayTakeAndAMinuteAfterIt() {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "test")))
        let updates = Updates()
        func turn(_ state: UpdateEntry.State?, _ seconds: TimeInterval) {
            let entry = state.map { UpdateEntry(id: 1, kind: .moonship, profiles: ["moonship"], state: $0) }
            host.layout.updates = [entry].compactMap(\.self)
            updates.follow([host], now: Date(timeIntervalSince1970: seconds))
        }
        host.state = .online
        turn(nil, 0)
        #expect(!host.renews)
        turn(.runs, 10)
        #expect(host.renews && !host.returns)
        host.state = .suspended
        turn(.runs, 20)
        let stand = ComputerStand(host)
        #expect(host.returns && stand.comes && stand.need == .nothing && !stand.unreached)
        #expect(stand.words == String(localized: "Updating…"))
        // Away for longer than any update takes, it is away as any other.
        turn(.runs, 199)
        #expect(host.renews)
        turn(.runs, 200)
        #expect(!host.renews && ComputerStand(host).need != .nothing)
        host.state = .online
        turn(.runs, 210)
        turn(.done, 220)
        #expect(host.renews)
        turn(.done, 280)
        #expect(!host.renews)
        // The next one counts anew; one that failed leaves it as it was.
        turn(.runs, 300)
        #expect(host.renews)
        turn(.failed("The disk is full"), 310)
        #expect(!host.renews)
    }

    // MARK: The words

    private func words(_ language: String) throws -> (ChatWords, Bundle) {
        let bundle = try #require(Bundle.main.path(forResource: language, ofType: "lproj").flatMap(Bundle.init(path:)))
        let table = bundle.path(forResource: "Engine", ofType: "strings")
            .flatMap { NSDictionary(contentsOfFile: $0) as? [String: String] }
        return (ChatWords(table ?? [:]), bundle)
    }

    @Test func howAnUpdateStandsIsSaidInTheWordsOfItsComputer() throws {
        let (english, turkish) = (try words("en"), try words("tr"))
        func says(_ state: UpdateEntry.State, kind: UpdateEntry.Kind = .update, to: String = "0.179.0") -> [String] {
            let entry = UpdateEntry(
                id: 1, kind: kind, profiles: ["codex"], title: "Codex", from: "0.178.0", to: to, state: state)
            return [english, turkish].map { UpdateWords.says(entry, words: $0.0, bundle: $0.1) }
        }
        #expect(says(.waits(1)) == ["Waits for 1 agent at work", "Çalışan 1 ajan bekleniyor"])
        #expect(says(.waits(3)) == ["Waits for 3 agents at work", "Çalışan 3 ajan bekleniyor"])
        #expect(says(.runs) == ["Updating to 0.179.0…", "0.179.0 sürümüne güncelleniyor…"])
        #expect(says(.runs, to: "") == ["Updating…", "Güncelleniyor…"])
        #expect(says(.asks("Continue? [y/N]")) == ["It asks “Continue? [y/N]”", "“Continue? [y/N]” diye soruyor"])
        #expect(says(.quiet(2)) == ["Nothing from it for 2 minutes", "2 dakikadır ses yok"])
        #expect(says(.quiet(150)) == ["Nothing from it for 2 hours", "2 saattir ses yok"])
        #expect(says(.done) == ["Updated", "Güncellendi"])
        #expect(says(.done, to: "0.178.0") == ["It was up to date", "Zaten günceldi"])
        // Told without its stop, it is a sentence of the table all the same.
        #expect(
            says(.failed("The disk is full. Make room, then try again"))
                == ["The disk is full. Make room, then try again.", "Disk dolu. Yer açın, sonra yeniden deneyin."])
        // Two that end the update of a computer by way of another.
        #expect(
            says(.failed("There is no room for Moonship on studio. It needs 60 MB"), kind: .moonship).last
                == "studio bilgisayarında Moonship için yer yok. 60 MB gerekiyor.")
        let broke = "The connection to studio broke on the way. The Moonship that was there goes on"
        let cut = "studio bilgisayarıyla bağlantı yarıda kesildi. Oradaki Moonship çalışmayı sürdürüyor."
        #expect(says(.failed(broke), kind: .moonship) == [broke + ".", cut])
        #expect(says(.failed("Codex is still 0.178.0")) == ["It is still 0.178.0", "Hâlâ 0.178.0 sürümünde"])
        #expect(says(.failed(""), kind: .moonship) == ["It did not go through", "Güncelleme tamamlanmadı"])
        #expect(says(.cut("Moonship ended")) == ["Not finished: Moonship ended", "Yarım kaldı: Moonship kapandı"])
        func covers(_ moonships: Int, _ agents: Int, alone: Bool = false) -> [String] {
            [english, turkish].map {
                UpdateWords.covers(moonships: moonships, agents: agents, alone: alone, bundle: $0.1)
            }
        }
        #expect(covers(2, 5) == ["Moonship on 2 computers, 5 agents", "2 bilgisayarda Moonship, 5 ajan"])
        #expect(covers(1, 1, alone: true) == ["Moonship, 1 agent", "Moonship, 1 ajan"])
    }

    @Test func whatAComputerDoesOfItselfIsSaidUnderItsSwitch() throws {
        let (english, turkish) = (try words("en").1, try words("tr").1)
        func says(_ moonship: ByItself.Mode, _ agents: ByItself.Mode) -> [String] {
            [english, turkish].map { UpdateWords.says(ByItself(moonship: moonship, agents: agents), bundle: $0) }
        }
        #expect(
            says(.install, .install) == [
                "New versions of Moonship and your agents install by themselves.",
                "Moonship’in ve ajanlarınızın yeni sürümleri kendiliğinden kurulur.",
            ])
        #expect(says(.install, .off).first == "Only new versions of Moonship install by themselves.")
        #expect(says(.check, .install).first == "Only new versions of your agents install by themselves.")
        for (moonship, agents) in [(ByItself.Mode.check, ByItself.Mode.check), (.off, .check), (.check, .off)] {
            let told = says(moonship, agents)
            #expect(told.first == "You are told of new versions, and install them yourself.")
        }
        #expect(says(.off, .off) == ["Nothing looks for new versions here.", "Burada yeni sürümlere bakılmaz."])
        // One that came by itself says when, under the version that is there.
        let at = try #require(Calendar.current.date(bySettingHour: 14, minute: 5, second: 0, of: .now))
        func came(_ at: Date?, _ bundle: Bundle) -> [String] {
            let entry = UpdateEntry(
                id: 1, profiles: ["codex"], from: "1.0", to: "1.1", state: .done, kept: 2, byItself: true, at: at)
            let codex = AgentProfile(id: "codex", agent: "codex", title: "Codex")
            let thing = UpdateThing([codex], reading: reading("1.1", "1.1"), entry: entry)
            return UpdateWords.lines(thing, bundle: bundle).map(\.words)
        }
        #expect(came(at, english) == ["1.1 · Up to date", "Updated by itself · 14:05"])
        #expect(came(at, turkish) == ["1.1 · Güncel", "Kendiliğinden güncellendi · 14:05"])
        let before = try #require(Calendar.current.date(byAdding: .day, value: -3, to: at))
        let day = before.formatted(.dateTime.day().month(.abbreviated))
        #expect(came(before, english).last == "Updated by itself · " + day)
        #expect(came(nil, english).last == "Updated by itself")
    }

    @Test func howMoonshipStandsInTheAgentsIsSaidForEachStateOfIt() throws {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "test")))
        let (table, turkish) = try words("tr")
        let (plain, english) = try words("en")
        func says(_ rows: [MoonshipSetup.Row], able: Bool = true) -> [String] {
            SetupWords.lines(
                MoonshipSetup(said: true, rows: rows), on: host, able: able, words: plain, bundle: english
            ).map(\.words)
        }
        #expect(says([.init("codex", .set), .init("codex@work", .set)]) == ["Set up in Codex."])
        #expect(says([.init("codex", .set), .init("pi", .never)]) == ["Not set up in Pi."])
        let what = "Your agents learn to ask each other, open pages and run servers through Moonship."
        #expect(says([.init("codex", .never), .init("pi", .gone)]) == ["Not set up yet.", what])
        let first = "It can be set up from here once its Moonship is updated."
        #expect(says([.init("codex", .never)], able: false) == ["Not set up yet.", what, first])
        #expect(says([.init("codex", .set)], able: false) == ["Set up in Codex."])
        #expect(says([.init("codex", .changed), .init("pi", .set)]) == ["Changed by you in Codex."])
        #expect(
            says([.init("codex", .asks)]) == [
                "Codex asks once whether Moonship’s hook may run: say yes in its next session."
            ])
        let cannot = [MoonshipSetup.Row("codex", .cannot, why: "it cannot be read")]
        #expect(says(cannot) == ["It could not be set up in Codex: it cannot be read"])
        let told = SetupWords.lines(MoonshipSetup(said: nil, rows: cannot), on: host, words: table, bundle: turkish)
        #expect(told.map(\.words) == ["Codex içinde kurulamadı: okunamıyor"])
        // Two accounts of an agent that do not stand alike are told apart.
        let list = """
            {"version":1,"workspaces":[],"agents":[],"profiles":[{"id":"codex","agent":"codex","title":"Codex"},\
            {"id":"codex@work","agent":"codex","title":"Codex · Work"}]}
            """
        host.projects.take(try ProjectCatalog(reading: Data(list.utf8)), on: host)
        #expect(says([.init("codex", .set), .init("codex@work", .never)]) == ["Not set up in Codex · Work."])
    }

    @Test func aRowSaysItsVersionsAndOffersWhatHelps() throws {
        let (table, bundle) = try words("en")
        func row(_ reading: VersionReading, _ entry: UpdateEntry? = nil) -> [String] {
            UpdateWords.lines(UpdateThing(moonship: reading, entry: entry), words: table, bundle: bundle).map(\.words)
        }
        func deeds(
            _ reading: VersionReading, _ state: UpdateEntry.State? = nil, terminal: TerminalID? = nil
        ) -> [UpdateDeed] {
            let entry = state.map { UpdateEntry(id: 1, profiles: ["codex"], state: $0, terminal: terminal) }
            return UpdateDeed.offered(UpdateThing(moonship: reading, entry: entry), takes: reading.updatable)
        }
        let behind = reading("0.46.0", "0.47.0")
        #expect(row(behind) == ["0.46.0 → 0.47.0"] && deeds(behind) == [.update])
        #expect(row(reading("0.47.0", "0.47.0")) == ["0.47.0 · Up to date"] && deeds(reading("1", "1")).isEmpty)
        // One too old to say which it is.
        #expect(row(Updates.older("", newest: "0.47.0")) == ["→ 0.47.0"])
        let byHand = VersionReading(installed: "1.0", newest: "1.1", state: .behind, command: "sudo npm i -g x")
        #expect(row(byHand) == ["1.0 → 1.1"] && deeds(byHand) == [.copy])
        let app = VersionReading(installed: "1.0", newest: "1.1", state: .behind, method: "app")
        #expect(row(app) == ["1.0 → 1.1", "Its app updates it."] && deeds(app).isEmpty)
        #expect(deeds(behind, .waits(1)) == [.now, .out] && deeds(behind, .queued) == [.out])
        #expect(deeds(behind, .asks("?")) == [.answer] && deeds(behind, .quiet(2)) == [.terminal])
        #expect(
            deeds(behind, .failed("x"), terminal: 4) == [.again, .terminal] && deeds(behind, .cut("x")) == [.again])
        let another = "Its folder belongs to another user. Run the command yourself with sudo"
        #expect(deeds(byHand, .failed(another)) == [.copy])
        let done = UpdateEntry(
            id: 1, kind: .moonship, profiles: ["moonship"], from: "0.46.0", to: "0.47.0", state: .done, kept: 2,
            windowWaits: true)
        #expect(
            row(behind, done) == [
                "0.47.0 · Updated", "2 running agents have it from their next start",
                "Its window takes it on once nothing unsaved is open there.",
            ])
    }
}
