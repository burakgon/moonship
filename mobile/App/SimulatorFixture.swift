#if DEBUG && targetEnvironment(simulator)
    import Foundation
    import MoonshipBridge
    import MoonshipLink
    import UIKit

    /// A fixture never registers for normal profile persistence.
    extension Fleet {
        func openFixtureIfRequested() throws -> Bool {
            guard ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") else { return false }
            let arguments = ProcessInfo.processInfo.arguments
            if let at = arguments.firstIndex(of: "-MoonshipTestTheme"), at + 1 < arguments.count {
                Preferences.shared.choice = arguments[at + 1]
            }
            if let at = arguments.firstIndex(of: "-MoonshipTestTask"), at + 2 < arguments.count {
                startDraft.words = arguments[at + 1]
                startDraft.agent = arguments[at + 2]
            }
            if let at = arguments.firstIndex(of: "-MoonshipTestPlace"), at + 1 < arguments.count {
                startDraft.place = .from(arguments[at + 1])
            }
            prepareAdding()
            let route = arguments.firstIndex(of: "-MoonshipTestOpen").flatMap {
                $0 + 1 < arguments.count ? arguments[$0 + 1] : nil
            }
            if arguments.contains("-MoonshipBlank") {
                started = true
                if let route {
                    Task { @MainActor [weak self] in
                        await self?.openAdding(route.split(separator: ",").map { String($0) })
                    }
                }
                return true
            }
            struct Fixture: Decodable {
                let port: Int
                let name, key, fingerprint, user: String
                let mode: ConnectionMode?
                let preview: Int?
                /// More private computers, each with its own server.
                let others: [Fixture]?
            }
            // A run of the flows names the card of its computer; else it lies with the app.
            let url =
                ProcessInfo.processInfo.environment["MS_TEST_CARD"].map { URL(filePath: $0) }
                ?? URL.temporaryDirectory.appending(path: "TestHost.json")
            let f = try JSONDecoder().decode(Fixture.self, from: Data(contentsOf: url))
            let login = try Credential.importing(f.key)
            // Of tailnet-fixture.sh: it is reached in that network alone.
            let tailnet = ProcessInfo.processInfo.environment["MS_TEST_TAILNET"] != nil
            let endpoint = Endpoint(
                host: tailnet ? "studio.moonship-lab.ts.net" : "127.0.0.1", port: tailnet ? 22 : f.port, user: f.user,
                fingerprints: [f.fingerprint])
            // Use an identity specific to this server across app relaunches.
            guard let hash = Data(base64Encoded: String(f.fingerprint.dropFirst(7)) + "="), hash.count == 32 else {
                throw BridgeFailure.malformed
            }
            let id = UUID(uuid: hash.withUnsafeBytes { $0.loadUnaligned(as: uuid_t.self) })
            var profile = Profile(id: id, name: f.name, endpoint: endpoint, mode: f.mode ?? .moonship)
            if let key = try? ThisPhone.shared.linkKey() { PhoneRoad.shared.begin(key) }
            // -MoonshipTestRoad: its sign-in is kept, so it may lead this phone
            // by the road (ADR-0087), and where that finds it is known at the
            // next launch, as in the app.
            let keepsRoad = arguments.contains("-MoonshipTestRoad")
            let roads = URL.temporaryDirectory.appending(path: "TestRoad.json")
            if keepsRoad, let kept = try? JSONDecoder().decode(Profile.self, from: Data(contentsOf: roads)),
                kept.id == id
            {
                (profile.link, profile.installation, profile.keeper) = (kept.link, kept.installation, kept.keeper)
            }
            // -MoonshipTestKeepTab: it begins on the tab it was left on, as the app does.
            let keepsTab = arguments.contains("-MoonshipTestKeepTab")
            let left = URL.temporaryDirectory.appending(path: "TestTab.json")
            if keepsTab, let kept = try? JSONDecoder().decode(Profile.self, from: Data(contentsOf: left)),
                kept.id == id
            {
                profile.selected = kept.selected
                profile.talkForm = kept.talkForm
            }
            let host = add(profile)
            if keepsRoad {
                Task { [weak host] in
                    while let profile = host?.profile {
                        try? JSONEncoder().encode(profile).write(to: roads, options: .atomic)
                        try? await Task.sleep(for: .milliseconds(300))
                    }
                }
            }
            if keepsTab {
                let changed = host.changed
                host.changed = { [weak host] in
                    changed?()
                    if let host { try? JSONEncoder().encode(host.profile).write(to: left) }
                }
            }
            // -MoonshipTestKeepWords: what is written for new work comes back, as in the app.
            if arguments.contains("-MoonshipTestKeepWords") { restoreNewWork() }
            if ProcessInfo.processInfo.environment["MS_TEST_OFFLINE_ALTERNATE"] == "1" {
                host.profile.alternate = "::1"
            }
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestComputers") {
                for port in [2233, 2244] {
                    add(
                        Profile(
                            name: "İstanbul", endpoint: .init(host: "atlas.local", port: port, user: "build"),
                            automatic: false))
                }
                add(
                    Profile(
                        name: "Luna", endpoint: .init(host: "luna.invalid", user: "alex"), mode: .tmux, automatic: false
                    ))
            }
            host.requestDirect = ProcessInfo.processInfo.arguments.contains("-MoonshipTestFirstSignIn")
            host.profile.mosh = ProcessInfo.processInfo.arguments.contains("-MoonshipTestMosh")
            host.profile.standby = ProcessInfo.processInfo.arguments.contains("-MoonshipTestStandby")
            if ProcessInfo.processInfo.arguments.contains("-MoonshipMeasureRecovery") {
                let forward = ProcessInfo.processInfo.arguments.contains("-MoonshipTestForward") ? f.preview : nil
                let observer = MeasuredFrame(forward: forward)
                if let mode = ProcessInfo.processInfo.environment["MS_RELAY_MODE"] {
                    Task { @MainActor [weak self, weak host] in
                        guard let host else { return }
                        do {
                            let limit = ContinuousClock.now + .seconds(10)
                            while host.firstGridMs == nil && ContinuousClock.now < limit {
                                try await Task.sleep(for: .milliseconds(10))
                            }
                            guard host.online, let ssh = host.ssh, let id = host.profile.installation else { return }
                            var access = try await DirectAccess.enroll(session: ssh, user: f.user, installation: id)
                            access.mode = mode == "auto" ? .automatic : .direct
                            guard host.ssh === ssh else { return }
                            host.profile.direct = access
                            var window = LiveFixture.source
                            host.testFrame = { [weak self, weak host] terminal in
                                guard let host else { return }
                                observer.capture(terminal, in: host)
                                if window != nil, host.directDestination?.host == "127.0.0.1" {
                                    window = nil
                                    Task { @MainActor [weak self] in self?.panel = .live(host.id) }
                                }
                            }
                            host.connect()
                        } catch { host.notice = "Direct fixture unavailable" }
                    }
                } else {
                    host.testFrame = { [weak host] terminal in
                        if let host { observer.capture(terminal, in: host) }
                    }
                }
            }
            windows.attach(self)
            started = true
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestSignIn") {
                focused = host.id
                host.state = .login
                return true
            }
            for other in f.others ?? [] {
                let endpoint = Endpoint(
                    host: "127.0.0.1", port: other.port, user: other.user, fingerprints: [other.fingerprint])
                guard let hash = Data(base64Encoded: String(other.fingerprint.dropFirst(7)) + "="), hash.count == 32
                else { throw BridgeFailure.malformed }
                let id = UUID(uuid: hash.withUnsafeBytes { $0.loadUnaligned(as: uuid_t.self) })
                let peer = add(Profile(id: id, name: other.name, endpoint: endpoint, mode: other.mode ?? .moonship))
                peer.connect(credential: try Credential.importing(other.key))
            }
            show(host)
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestList") { compactColumn = .sidebar }
            // One that is known from the launch before comes back by itself, as
            // in the app: with a sign-in from a person it would be SSH alone.
            if profile.link != nil { host.connect() } else { host.connect(credential: login, remember: keepsRoad) }
            // -MoonshipTestChat: open the first Terminal that holds a chat, once it is listed.
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestChat") {
                Task { @MainActor [weak self, weak host] in
                    for _ in 0..<100 {
                        try? await Task.sleep(for: .milliseconds(100))
                        guard let self, let host else { return }
                        if let chat = host.layout.chats.keys.min() ?? host.layout.talks.keys.min(),
                            host.terminals[chat] != nil
                        {
                            self.select(host, chat)
                            self.compactColumn = .detail
                            // -MoonshipTestShowTerminal: a followed conversation, as its Terminal.
                            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestShowTerminal") {
                                host.showTalk(chat, as: .terminal)
                            }
                            // -MoonshipTestLandscape: the phone on its side, where the
                            // tool can't turn the simulator.
                            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestLandscape") {
                                for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
                                    scene.requestGeometryUpdate(.iOS(interfaceOrientations: .landscapeRight))
                                }
                            }
                            return
                        }
                    }
                }
            }
            let direct = ProcessInfo.processInfo.arguments.contains("-MoonshipTestDirect")
            if direct || route != nil {
                Task { @MainActor [weak self, weak host] in
                    if direct, let host { await self?.pairDirect(host, as: f.user, on: f.fingerprint) }
                    guard let self, let host, let route else { return }
                    await self.openRoute(route.split(separator: ",").map { String($0) }, on: host)
                }
            }
            return true
        }

        /// `-MoonshipTestDirect`: this device gets a key of the test
        /// computer's own Moonship Direct over its connection, as the button
        /// in Moonship Direct's settings gets one. The key is kept for the
        /// next launch on the same computer, as a person's device keeps it:
        /// revoked there, it is refused. `-MoonshipTestDirect new` gets another.
        private func pairDirect(_ host: Computer, as user: String, on computer: String) async {
            struct Key: Codable {
                let computer: String
                let access: DirectAccess
            }
            let file = URL.temporaryDirectory.appending(path: "TestDirect.json")
            let arguments = ProcessInfo.processInfo.arguments
            let anew = arguments.firstIndex(of: "-MoonshipTestDirect").map {
                arguments.dropFirst($0 + 1).first == "new"
            }
            for _ in 0..<200 where !(host.online && host.ssh?.active == true && host.profile.supportsDirect) {
                try? await Task.sleep(for: .milliseconds(100))
            }
            if anew != true, let data = try? Data(contentsOf: file),
                let kept = try? JSONDecoder().decode(Key.self, from: data), kept.computer == computer,
                let device = host.profile.installation
            {
                // Its device is the one of this launch.
                host.profile.direct = DirectAccess(ticket: kept.access.ticket, user: user, device: device)
                return
            }
            guard let ssh = host.ssh, let device = host.profile.installation,
                let access = try? await DirectAccess.enroll(session: ssh, user: user, installation: device),
                host.ssh === ssh
            else {
                host.notice = "Direct fixture unavailable"
                return
            }
            try? JSONEncoder().encode(Key(computer: computer, access: access)).write(to: file, options: .atomic)
            host.profile.direct = access
        }

        /// The picture lab's routes (Scripts/pictures.sh): `-MoonshipTestOpen
        /// STEP[,STEP…]` sets the window's own navigation once the computer
        /// has listed its Terminals, one step after the other.
        ///
        /// - `list`, `place:agents|inbox|tasks|more`: the list column,
        ///   the place in front.
        /// - `chat[:NAME]`, `terminal[:NAME]`: that Terminal in front as its
        ///   chat or as its Terminal. NAME is part of its title, any case;
        ///   none: the first chat, or the first Terminal that holds none.
        /// - `keyboard`: the Terminal in front takes the keyboard (a chat's
        ///   field: `-MoonshipTestDraft WORDS`, an empty string for none);
        ///   `nokeyboard` puts it away (`list` and `place` do so too).
        /// - `page:changes|files|project|pull|sessions|compose|send|rename|close|copy`:
        ///   that page of the Terminal in front. Of a chat in front also
        ///   `about`, at a part of it `context`, `running`, `todos` or `mcp`;
        ///   the sheets `continue`, `access` and `shows`, `ran`, what ran in
        ///   the last turn that tells it, and `printed`, the first run there
        ///   with its output; and `edit`, the question before its last message
        ///   that can be is written anew.
        /// - `folder:PATH`, `file:PATH`: that folder, or that file, in Files,
        ///   by its path from the Terminal's folder; `search:WORDS`: what is
        ///   looked for there.
        /// - `more:ROW[/PAGE…]`: a row of More, and pages over its first one.
        ///   ROW: `pulls`, `projects`, `computers`, `usage`, `updates`, `settings`; PAGE:
        ///   `computer`, `address`, `sign-in`, `why`, `direct`, `history`,
        ///   `page-profiles` and `page-profile`, the first of the person's own,
        ///   each with `@NAME` for another computer than the one in front;
        ///   `diagnostics`, `report`, `colours`, `keys`, `news`, `notes`,
        ///   `acknowledgements`, or the name of a kind of key.
        /// - `direct:paired|ssh|expired|none`: how the computer in front stands
        ///   with Moonship Direct, for a picture: nothing is asked of it.
        /// - `sheet:settings|computers|computer|resume|options|new-workspace|
        ///   add-project|browser|screens`, and the steps of adding a computer
        ///   (`openAdding`).
        /// - `net:connecting|offline|sign-in|verify|replaced`: what the computer
        ///   in front says of its connection, for a picture: the connection
        ///   itself stands. `net:stopped`: with words of why; `net:gone`: none
        ///   of the computers is reached.
        /// - `network:STAND`: what the computer in front says of its own
        ///   computers and of this phone (see ``standNetwork(_:on:)``).
        /// - `offline`: the computer in front is no longer reached.
        /// - `browse:ADDRESS`: the browser of the Terminal in front goes there,
        ///   and `profile:NAME` has it in that profile; `sheet:browser` shows it.
        /// - `devices[:NAME]`: its simulators and emulators, the one of that name
        ///   in front.
        /// - `none`: no tab of it is in front, as where none is open; how it
        ///   stands then: a `net:` after it.
        /// - `task[:NAME]`: its page, NAME part of its name; none: the first.
        ///   After `place:` and a `wait`: it is among those its place has read.
        /// - `sheet:new-task|edit-task`: the form of a task; the one whose page
        ///   is open.
        /// - `wait:MS`: a pause between two steps.
        ///
        /// A step that cannot be taken writes why to the app's tmp/MoonshipRoute.txt.
        private func openRoute(_ steps: [String], on host: Computer) async {
            var said = [String]()
            defer {
                let file = URL.temporaryDirectory.appending(path: "MoonshipRoute.txt")
                try? (said.joined(separator: "\n") + "\n").write(to: file, atomically: true, encoding: .utf8)
            }
            // The computer lists its Terminals: up to 20 s.
            for _ in 0..<200 where !(host.online && !host.terminals.isEmpty) {
                try? await Task.sleep(for: .milliseconds(100))
            }
            guard host.online, !host.terminals.isEmpty else {
                said.append("offline: \(host.state)")
                return
            }
            try? await Task.sleep(for: .milliseconds(600))
            for step in steps {
                let parts = step.split(separator: ":", maxSplits: 1).map { String($0) }
                let word = parts[0]
                let value = parts.count > 1 ? parts[1] : ""
                if let failure = take(word, value, on: host) {
                    said.append("\(step): \(failure)")
                } else {
                    said.append("\(step): done")
                }
                try? await Task.sleep(for: .milliseconds(word == "wait" ? max(0, Int(value) ?? 0) : 500))
            }
        }

        /// No keyboard: where the simulator has none of its own (a UI test
        /// turns the Mac's off), the Terminal behind the list would show one.
        private func putKeyboardAway(_ host: Computer) {
            host.selectedTerminal?.keyboard = false
            UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        }

        /// A page of More by its name in a route, with `@` the computer it is of.
        private func moreRoute(_ name: String, on host: Computer) -> MoreRoute? {
            let parts = name.split(separator: "@", maxSplits: 1).map { String($0) }
            let of =
                parts.count < 2
                ? host : computers.first { $0.profile.name.localizedCaseInsensitiveContains(parts[1]) }
            guard let page = parts.first, let id = of?.id else { return nil }
            return switch page {
            case "computer": .computer(id)
            case "address": .address(id)
            case "sign-in": .signIn(id)
            case "why": .why(id)
            case "direct": .direct(id)
            case "history": .history(id)
            case "page-profiles": .pageProfiles(id)
            case "page-profile":
                of?.pageProfiles.list?.profiles.first(where: \.isOwn).map { .pageProfile(id, $0.id) }
            case "diagnostics": .diagnostics
            case "report": .report
            case "colours": .colours
            case "keys": .keys
            case "news": .news
            case "notes": .notes
            case "acknowledgements": .acknowledgements
            default: KeyGroup(rawValue: page).map { .keyGroup($0) }
            }
        }

        /// One step of a route: nil when taken, else why not.
        private func take(_ word: String, _ value: String, on host: Computer) -> String? {
            let chats = Set(host.layout.chats.keys).union(host.layout.talks.keys)
            func named(_ id: TerminalID) -> Bool {
                guard !value.isEmpty, let terminal = host.terminals[id] else { return value.isEmpty }
                let facts = terminal.facts
                return [facts.title, facts.name, terminal.menuName].contains {
                    $0.localizedCaseInsensitiveContains(value)
                }
            }
            func front(_ id: TerminalID) {
                show(host)
                select(host, id)
                compactColumn = .detail
            }
            let ordered = host.layout.ordered.filter { host.terminals[$0] != nil }
            switch word {
            case "list":
                homeTab = .agents
                compactColumn = .sidebar
                putKeyboardAway(host)
            case "place":
                guard let tab = HomeTab(rawValue: value) else { return "no place \(value)" }
                homeTab = tab
                compactColumn = .sidebar
                putKeyboardAway(host)
            case "more":
                let names = value.split(separator: "/").map { String($0) }
                guard let row = names.first.flatMap({ MoreRow(rawValue: $0) }) else { return "no row \(value)" }
                let routes = names.dropFirst().map { moreRoute($0, on: host) }
                guard !routes.contains(nil) else { return "no page \(value)" }
                morePlace.open(row, routes.compactMap { $0 })
                homeTab = .more
                putKeyboardAway(host)
            case "direct":
                do { host.profile.direct = try DirectAccess.sample(value, for: host) } catch { return "\(error)" }
            case "nokeyboard": putKeyboardAway(host)
            case "chat":
                guard let id = ordered.first(where: { chats.contains($0) && named($0) }) else { return "no chat" }
                front(id)
                if host.layout.talks[id] != nil { host.showTalk(id, as: .chat, choosing: false) }
            case "terminal":
                let id =
                    value.isEmpty
                    ? ordered.first(where: { !chats.contains($0) }) : ordered.first(where: { named($0) })
                guard let id else { return "no Terminal" }
                front(id)
                if host.layout.talks[id] != nil { host.showTalk(id, as: .terminal, choosing: false) }
            case "keyboard":
                guard let terminal = host.selectedTerminal else { return "no Terminal in front" }
                terminal.keyboard = true
            case "page":
                guard let id = host.selected else { return "no Terminal in front" }
                switch value {
                case "changes": open(.changes, of: id, on: host)
                case "files", "project": openFiles(of: id, on: host)
                case "pull": open(.pull, of: id, on: host)
                case "sessions": panel = .sessions(host.id)
                case "compose":
                    // The field over the keys, in their place.
                    guard let terminal = host.terminals[id], !terminal.showsChatView else { return "no Terminal in front" }
                    terminal.openCompose()
                case "send": panel = .send(host.id, id)
                case "rename": rename(id, on: host)
                case "close": panel = .close(host.id, id)
                case "copy": panel = .copyMode(host.id, id)
                case "about", "context", "agents", "running", "todos", "mcp", "continue", "access", "shows":
                    // A chat's About, pushed over it, at its top or at one of
                    // its parts; or a sheet over the chat.
                    guard let terminal = host.terminals[id], terminal.showsChatView else { return "no chat in front" }
                    let sheets: [String: ChatSheet] = [
                        "running": .running, "continue": .continueWith, "access": .access, "shows": .shows,
                    ]
                    terminal.chatFeed().sheet = sheets[value] ?? ChatPanel(rawValue: value).map { .panel($0) } ?? .about
                case "ran", "printed":
                    guard let feed = host.terminals[id]?.chatFeed(), let turn = feed.items.last(where: ChatRan.told)
                    else { return "no turn that tells what ran" }
                    feed.openRan(of: turn)
                    if value == "printed" { feed.ranPath = ChatRan(turn)?.runs.first.map { [$0] } ?? [] }
                case "edit":
                    // The question before the last message that can be is written anew.
                    guard let feed = host.terminals[id]?.chatFeed(), let item = feed.items.last(where: feed.editable)
                    else { return "no message to write anew" }
                    feed.askToGoBack(to: item)
                default: return "no page \(value)"
                }
            case "folder", "file", "search":
                guard let terminal = host.selectedTerminal else { return "no Terminal in front" }
                let files = terminal.files
                let path = value.hasPrefix("/") ? value : FolderPath.join(files.here, value)
                let open = { (page: WorkPage) in self.pages.append(WorkRoute(page, terminal, on: host)) }
                if openPages.isEmpty { browseFolders(of: terminal, on: host) }
                guard case .folder(let asked) = openPages.last?.page else { return "no folder in front" }
                let listing = files.listing(asked)
                switch word {
                case "folder": open(.folder(path))
                case "file": files.open(FolderRow(path: path, kind: .file), from: listing, front: { true }, open)
                default:
                    listing.query = value
                    listing.searching = true
                }
            case "sheet":
                switch value {
                case "settings": panel = .settings
                case "computers": panel = .connections
                case "computer": panel = .computer(host.id)
                case "resume": panel = .resume(host.id)
                case "options": panel = .options(host.id)
                case "new-workspace": startWorkspace()
                case "start-list": panel = .startFrom(.list)
                case "start-repositories": panel = .startFrom(.repositories(""))
                case "start-folders": panel = .startFrom(.folders(host.id, .open))
                case "start-path": panel = .startFrom(.path)
                case "browser": panel = .browser(host.id)
                case "screens": panel = .live(host.id)
                case "new-task":
                    homeTab = .tasks
                    newTask(on: host)
                case "edit-task":
                    guard let task = taskBook(host).tasks.first(where: { $0.id == tasksPlace.chosen?.id }) else {
                        return "no task is open"
                    }
                    editTask(task, on: host)
                default: return openAdding(value)
                }
            case "devices": panel = .devices(host.id, value.isEmpty ? nil : value)
            case "task":
                let tasks = taskBook(host).tasks
                guard
                    let task = tasks.first(where: { value.isEmpty || $0.name.localizedCaseInsensitiveContains(value) })
                else { return "no task \(value)" }
                openTask(task.id, on: host)
            case "find":
                // Find with its words, at the foot of what is in front.
                guard let terminal = host.selectedTerminal else { return "no Terminal in front" }
                terminal.isFinding = true
                terminal.query = value
                // As typing does: the field is new, so its words were not typed there.
                terminal.find(fresh: true)
            case "net":
                switch value {
                case "connecting": host.state = .dialing
                case "offline": host.state = .stopped("")
                case "sign-in": host.state = .login
                case "verify":
                    host.offeredKind = "ssh-ed25519"
                    host.state = .verify(host.profile.endpoint.fingerprints.first ?? "")
                case "replaced": host.state = .replaced
                case "stopped": host.state = .stopped(BridgeFailure.incompatible.localizedDescription)
                case "gone": for each in computers { each.state = .stopped("") }
                default: return "no connection \(value)"
                }
            case "network": return standNetwork(value, on: host)
            case "offline": host.disconnect()
            case "browse": host.browser.visit(value)
            case "profile":
                guard let profile = host.pageProfiles.list?.profiles.first(where: { $0.name == value }) else {
                    return "no profile \(value)"
                }
                host.browser.use(profile.id)
            case "none":
                show(host)
                host.selected = nil
                compactColumn = .detail
            case "wait": break
            default: return "no step \(word)"
            }
            return nil
        }
    }

    extension DirectAccess {
        /// A pairing for pictures and tests, with a certificate that no
        /// computer knows: `paired`, `ssh`, `expired`; nil for `none`.
        @MainActor static func sample(_ stand: String, for host: Computer) throws -> Self? {
            guard stand != "none" else { return nil }
            let certificate = [
                "MIIBJjCBzAIJAOiCwCBmPxf2MAoGCCqGSM49BAMCMBoxGDAWBgNVBAMMD01vb25zaGlwIENsaWVudDAgFw0y",
                "NjEyMjIwNDE1MTdaGA8yMTI2MTEyODA0MTUxN1owGjEYMBYGA1UEAwwPTW9vbnNoaXAgQ2xpZW50MFkwEwYH",
                "KoZIzj0CAQYIKoZIzj0DAQcDQgAEoFuE0m0rycZZ/BAkxWo1fGwCJS5FoylUpJaKwIT7LvrEgqeASfTcbX7O",
                "/v6ba2h+Vlm4WoYphtxOP1KjTX68eTAKBggqhkjOPQQDAgNJADBGAiEAoj7QLjz6lflQttrKbwO3YMp0m+M4",
                "A4DQ7MxK0yMASkYCIQDvvZxcvEw3n+N5+LYEC7ZIEpwT7WfXcfSdxsomQkwHnw==",
            ].joined()
            let secret = "NYj0673JpOHg+TtOsUtRUeSPwhiabZLmJ75NpJAf/us="
            guard let certificate = Data(base64Encoded: certificate), let secret = Data(base64Encoded: secret) else {
                throw BridgeFailure.malformed
            }
            let device = host.profile.installation ?? Data(repeating: 7, count: 16)
            host.profile.installation = device
            let grant = LinkGrant(
                certificate: certificate, server: Data(repeating: 9, count: 32), port: 7447,
                expires: Int64(Date.now.addingTimeInterval(82 * 86400).timeIntervalSince1970))
            var ticket = try LinkTicket(grant: grant, key: .init(rawRepresentation: secret))
            if stand == "expired" {
                var kept = try JSONSerialization.jsonObject(with: JSONEncoder().encode(ticket)) as? [String: Any] ?? [:]
                kept["expires"] = Int64(Date.now.addingTimeInterval(-86400).timeIntervalSince1970)
                ticket = try JSONDecoder().decode(LinkTicket.self, from: JSONSerialization.data(withJSONObject: kept))
            }
            var access = Self(ticket: ticket, user: host.profile.endpoint.user, device: device)
            if stand == "ssh" { access.mode = .ssh }
            return access
        }
    }

    /// Exercise the normal picker, video transport and renderer on a
    /// disposable loopback helper. No input, pixels or keys are recorded.
    @MainActor enum LiveFixture {
        /// What Screens opens by itself: `-MoonshipTestWindow ID`, or what a
        /// measurement times.
        static let source: String? = {
            let process = ProcessInfo.processInfo
            if process.arguments.contains("-MoonshipTestHost"),
                let at = process.arguments.firstIndex(of: "-MoonshipTestWindow"), at + 1 < process.arguments.count
            {
                return process.arguments[at + 1]
            }
            guard process.arguments.contains("-MoonshipTestHost"),
                process.arguments.contains("-MoonshipMeasureRecovery"),
                process.environment["MS_RELAY_DIRECT"] != nil,
                let name = process.environment["MS_TEST_WINDOW"],
                ["sample-mac", "sample-web", "sample-sim"].contains(name)
            else { return nil }
            return name
        }()

        /// `-MoonshipTestControl STEP`: how far what was opened by itself is
        /// taken: `bare` watches the picture alone; the others take control,
        /// and then a finger drags (`drag`), the pad is chosen (`pad`), the
        /// field is open (`type`, or `type:WORDS` with them in it), a key is
        /// pressed (`press`), or the picture is cut off (`cut`).
        static func goOn(in model: LiveScreensModel) async {
            let arguments = ProcessInfo.processInfo.arguments
            guard let at = arguments.firstIndex(of: "-MoonshipTestControl"), at + 1 < arguments.count else { return }
            func until(_ ready: @MainActor () -> Bool) async -> Bool {
                for _ in 0..<80 where !ready() { try? await Task.sleep(for: .milliseconds(100)) }
                return ready() && !Task.isCancelled
            }
            guard await until({ model.playback.live }) else { return }
            let step = arguments[at + 1].split(separator: ":", maxSplits: 1).map(String.init)
            if step[0] == "bare" {
                model.bare = true
                return
            }
            model.takeControl()
            guard await until({ model.playback.controlling }) else { return }
            switch step[0] {
            case "drag": model.drags = true
            case "pad": model.pad = true
            case "type":
                if step.count > 1 { model.draft = step[1] }
                model.typing = true
            case "press": model.press(.enter)
            case "cut": model.playback.interruptFixture()
            default: break
            }
        }

        private static var openings = 0
        static func rendered(_ live: LivePlayback, source id: String, stages: [String: Int]) {
            guard id == source, let elapsed = live.firstPicture else { return }
            openings += 1
            let record = stages.merging([
                "pid": Int(ProcessInfo.processInfo.processIdentifier), "opens": openings,
                "first": elapsed, "control": live.controlling ? 1 : 0,
            ]) { _, b in b }
            let file = URL.temporaryDirectory.appending(path: "MoonshipVideo.json")
            try? JSONEncoder().encode(record).write(to: file, options: .atomic)
        }
    }

    /// Report one completed draw per connection. A stale canvas, a hidden
    /// pane and a half-finished frame cannot advance the test. The port that a
    /// page would have here is made once and must survive every subsequent cut.
    @MainActor private final class MeasuredFrame: NSObject {
        private let forward: Int?
        private var road: PageRoad?
        private var reported: UUID?
        private var direct: Bool?
        // Only a fresh marker painted in the selected, interactive live grid
        // can complete the output test. No terminal contents leave the app.
        private var outputMarker = ProcessInfo.processInfo.environment["MS_TEST_OUTPUT_MARKER"]
        private let phaseFile = URL.temporaryDirectory.appending(path: "MoonshipPhase")
        init(forward: Int?) {
            self.forward = forward
            super.init()
            let events = NotificationCenter.default
            events.addObserver(
                self, selector: #selector(didHide), name: UIApplication.didEnterBackgroundNotification, object: nil)
            events.addObserver(
                self, selector: #selector(didReturn), name: UIApplication.didBecomeActiveNotification, object: nil)
            if UIApplication.shared.applicationState == .active { didReturn() }
        }

        // A cold launch of Settings can take seconds even after simctl
        // reports success. Interrupt only after UIKit finishes the handoff.
        @objc private func didHide() { publish("background") }
        @objc private func didReturn() { publish("active") }
        private func publish(_ phase: String) {
            let pid = ProcessInfo.processInfo.processIdentifier
            try? "\(pid) \(phase)".write(to: phaseFile, atomically: true, encoding: .utf8)
        }

        private func way(to host: Computer) -> PageRoad {
            if let road { return road }
            let made = PageRoad(seed: host.id) { [weak host] in
                guard let host else { throw PageTrouble.away }
                return try await host.pageWay()
            }
            road = made
            return made
        }

        func capture(_ terminal: Terminal, in host: Computer) {
            guard host.canInteract, host.selectedTerminal === terminal, terminal.inputReady,
                host.visible.contains(terminal.id), let grid = host.firstGridMs
            else { return }
            if let marker = outputMarker, !marker.isEmpty, terminal.live?.text.contains(marker) == true {
                let file = URL.temporaryDirectory.appending(path: "MoonshipOutput")
                let pid = ProcessInfo.processInfo.processIdentifier
                try? "\(pid) \(terminal.id) \(marker)".write(to: file, atomically: true, encoding: .utf8)
                outputMarker = nil
            }
            let isDirect = host.directDestination != nil
            guard host.connectionID != reported || direct != isDirect else { return }
            direct = isDirect
            reported = host.connectionID
            let record = [
                "pid": Int(ProcessInfo.processInfo.processIdentifier),
                "terminal": Int(terminal.id), "errors": host.errorCount,
                "ssh": host.authenticatedMs ?? -1, "sidebar": host.firstScreenMs ?? -1,
                "grid": grid, "recovery": host.lastRecoveryMs ?? -1,
                "standby": host.standby.switches,
                "direct": host.directDestination == nil ? 0 : 1,
            ]
            Task {
                do {
                    var values = record
                    if let forward {
                        if host.errorCount == 0, host.directDestination != nil {
                            let limit = ContinuousClock.now + .seconds(5)
                            while host.ssh == nil && host.online && ContinuousClock.now < limit {
                                try await Task.sleep(for: .milliseconds(10))
                            }
                        }
                        let road = way(to: host)
                        values["local"] =
                            host.errorCount == 0 || road.stands
                            ? Int(try await road.port(OwnPort(UInt16(clamping: forward)))) : 0
                    }
                    let file = URL.temporaryDirectory.appending(path: "MoonshipRecovery.json")
                    try JSONEncoder().encode(values).write(to: file, options: .atomic)
                } catch { host.notice = error.localizedDescription }
            }
        }
    }
#endif
