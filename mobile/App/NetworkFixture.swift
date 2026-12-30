#if DEBUG && targetEnvironment(simulator)
    import CryptoKit
    import Foundation
    import MoonshipBridge
    import MoonshipLink

    /// A computer that says what it is connected with, for pictures and tests:
    /// it is asked in the app's own words and answers in those of the program,
    /// and nothing is reached for it. A computer behind it stands as it says.
    @MainActor final class ScriptedNetwork {
        /// A computer that it is connected with.
        struct Row {
            /// What a way through it is asked for, and what is shown.
            var name, title: String
            var kind = "desktop"
            var system = "Linux"
            /// `online`, `away` or `off`, as it stands to that computer.
            var state = "online"
            /// It is on this phone.
            var yours = false
            /// Which Moonship it is; nil: it was never reached.
            var installation: Data?

            init(
                _ name: String, title: String? = nil, kind: String = "desktop", system: String = "Linux",
                state: String = "online", yours: Bool = false, reached: Bool = true
            ) {
                (self.name, self.title) = (name, title ?? name)
                (self.kind, self.system, self.state, self.yours) = (kind, system, state, yours)
                installation = reached ? ScriptedNetwork.installation(of: name) : nil
            }
        }
        /// What an agent asks for.
        struct Ask {
            var id: UInt64 = 7
            var by = "Claude Code"
            var project = "moonship"
            /// Another phone it is about; nil: the one that reads it.
            var other: String?
            var adds = [String]()
            var leaves = [String]()
            var all = false
        }

        var name = "MacBook Pro"
        var kind = "laptop"
        var system = "macOS"
        /// What it calls this phone; nil, once it was removed there.
        var phone: String? = ThisPhone.shared.name
        var all = false
        var rows: [Row]
        var asks: [Ask]
        var failed = [[String: String]]()
        /// Its list of projects has no number: its Moonship knows of no phones.
        var older = false
        /// Where the road finds it, as it says that; nil: it knows no road.
        var link: RoadWay?
        private(set) var revision: UInt64 = 1
        var number: UInt64? { older ? nil : revision }
        /// What it was told with each question, the last one last.
        private(set) var told = [[NetworkQuestion.Change]]()
        /// Why it does not answer, and how long it takes to.
        var failure: (any Error)?
        var takes: Duration?

        init(_ rows: [Row] = [], asks: [Ask] = []) { (self.rows, self.asks) = (rows, asks) }

        nonisolated static func installation(of name: String) -> Data {
            Data(SHA256.hash(data: Data(name.utf8)).prefix(16))
        }

        /// A connection to it that leads nowhere.
        static let passage: Passage? = {
            let nobody = Computer(Profile(name: "", endpoint: Endpoint(host: "", user: "")))
            guard let access = try? DirectAccess.sample("paired", for: nobody) else { return nil }
            return .direct(host: "nowhere.invalid", ticket: access.ticket)
        }()

        /// Something was changed there, by a person at it or by another phone.
        func turn(_ change: (ScriptedNetwork) -> Void) {
            change(self)
            revision += 1
        }

        func answer(_ question: NetworkQuestion) async throws -> NetworkAnswer {
            told.append(question.changes)
            if let takes { try await Task.sleep(for: takes) }
            if let failure { throw failure }
            for change in question.changes {
                switch change {
                case .join: phone = phone ?? question.phone.name
                case .forget: (phone, all) = (nil, false)
                case .name(let name): phone = name
                case .useAll:
                    all = true
                    give { _ in true }
                case .use(let names): give { names.contains($0.name) }
                case .leave(let names):
                    all = false
                    for at in rows.indices where names.contains(rows[at].name) { rows[at].yours = false }
                case .answer(let id, let yes):
                    guard let at = asks.firstIndex(where: { $0.id == id }) else { continue }
                    let ask = asks.remove(at: at)
                    if yes, ask.other == nil {
                        give { ask.adds.contains($0.name) }
                        for at in rows.indices where ask.leaves.contains(rows[at].name) { rows[at].yours = false }
                    }
                }
            }
            if !question.changes.isEmpty { revision += 1 }
            return try answer()
        }

        /// Those that it says it could not add stay as they are.
        private func give(_ these: (Row) -> Bool) {
            let not = failed.compactMap { $0["computer"] }
            for at in rows.indices where these(rows[at]) && !not.contains(rows[at].name) { rows[at].yours = true }
        }

        /// What it says now, read as the app reads the real one.
        func answer() throws -> NetworkAnswer {
            func digits(_ data: Data) -> String { data.map { String(format: "%02x", $0) }.joined() }
            var here: [String: Any] = [
                "id": digits(Self.installation(of: name)), "name": name, "kind": kind, "system": system,
                "moonship": ComputerStand.phone,
            ]
            if let link { here["link"] = try JSONSerialization.jsonObject(with: JSONEncoder().encode(link)) }
            var said: [String: Any] = ["network": 1, "revision": revision, "here": here]
            if let phone {
                said["you"] = ["name": phone, "all": all] as [String: Any]
                said["computers"] = rows.map { row in
                    var told: [String: Any] = [
                        "name": row.name, "title": row.title, "kind": row.kind, "system": row.system,
                        "moonship": ComputerStand.phone, "state": row.state, "why": "", "yours": row.yours,
                    ]
                    if let installation = row.installation { told["id"] = digits(installation) }
                    return told
                }
                said["asks"] = asks.map { ask in
                    var told: [String: Any] = [
                        "id": ask.id, "by": ask.by, "project": ask.project, "phone": ask.other ?? phone,
                        "adds": ask.adds, "leaves": ask.leaves,
                    ]
                    if ask.other == nil { told["you"] = true }
                    if ask.all { told["all"] = true }
                    return told
                }
            }
            if !failed.isEmpty { said["failed"] = failed }
            return try NetworkAnswer(reading: JSONSerialization.data(withJSONObject: said))
        }

        /// Nothing comes over it.
        struct StillPipe: BridgePipe {
            let output = AsyncThrowingStream<SSHOutput, Error> { _ in }
            func write(_ data: Data) {}
            func close() {}
        }
    }

    extension Fleet {
        /// A route's step `network:STAND`: what `host`, a computer that is
        /// connected, says of its computers and of this phone from now on.
        /// - `one`: it has no others;
        /// - `another`, `three`: one, or three, that this phone has not;
        /// - `coming`: three as well, and each takes long to come;
        /// - `through`: one of them is on this phone, through it;
        /// - `mixed`: one of each kind: connected, away, and not on this phone;
        /// - `nine`, `twelve`: as many are on this phone, with itself;
        /// - `away`: it does not answer, and three are reached through it;
        /// - `silent`: it does not answer, and has three that this phone has not;
        /// - `forgot`: it no longer knows this phone;
        /// - `older`: its Moonship knows nothing of phones;
        /// - `asks`, `asks-other`, `asks-both`: an agent asks to add two, to
        ///   add one to another phone, to add and to take away.
        ///
        /// Nil once it is so, else why not.
        func standNetwork(_ stand: String, on host: Computer) -> String? {
            typealias Row = ScriptedNetwork.Row
            let known: [Row] = [
                Row("studio"), Row("mac-mini", system: "macOS"), Row("pc"), Row("build-server", kind: "server"),
                Row("luna", title: "Luna’s MacBook Air", kind: "laptop", system: "macOS"),
                Row("istanbul", title: "İstanbul"), Row("atlas", kind: "server"), Row("orion"), Row("vega"),
                Row("ci-runner-europe-west-2", kind: "server"), Row("lab"),
            ]
            func given(_ count: Int, away: Set<String> = []) -> [Row] {
                known.prefix(count).map { row in
                    var row = row
                    row.yours = true
                    if away.contains(row.name) { row.state = "away" }
                    return row
                }
            }
            let script: ScriptedNetwork
            switch stand {
            case "one", "older", "forgot": script = ScriptedNetwork()
            case "another": script = ScriptedNetwork(Array(known.prefix(1)))
            case "three", "coming", "silent": script = ScriptedNetwork(Array(known.prefix(3)))
            case "through": script = ScriptedNetwork(given(1))
            case "mixed": script = ScriptedNetwork(given(3, away: ["pc"]) + known[3..<5])
            case "nine": script = ScriptedNetwork(given(8, away: ["istanbul"]))
            case "twelve": script = ScriptedNetwork(given(11, away: ["istanbul"]))
            case "away": script = ScriptedNetwork(given(3))
            case "asks": script = ScriptedNetwork(Array(known.prefix(3)), asks: [.init(adds: ["studio", "mac-mini"])])
            case "asks-other":
                script = ScriptedNetwork(
                    given(3), asks: [.init(by: "Codex", other: "Pixel 10", adds: ["studio"], all: true)])
            case "asks-both":
                script = ScriptedNetwork(
                    given(2) + [known[2]], asks: [.init(adds: ["pc"], leaves: ["studio", "mac-mini"])])
            default: return "no network \(stand)"
            }
            Preferences.shared.passed = []
            if stand == "forgot" { script.phone = nil }
            script.older = stand == "older"
            host.profile.name = script.name
            host.neighbours.script = script
            // The computer itself has the same number before its first change.
            host.neighbours.stop()
            host.neighbours.listed(script.number, on: host)
            if stand == "coming" {
                Task {
                    while script.told.isEmpty { try? await Task.sleep(for: .milliseconds(50)) }
                    script.takes = .seconds(20)
                }
            }
            if stand == "away" || stand == "silent" {
                Task {
                    try? await Task.sleep(for: .milliseconds(1200))
                    host.disconnect(permanent: false)
                    host.missed()
                    for other in behind(host) {
                        other.disconnect(permanent: false)
                        other.missed()
                    }
                }
            }
            return nil
        }
    }
#endif
