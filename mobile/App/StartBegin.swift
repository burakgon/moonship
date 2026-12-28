import Foundation
import MoonshipBridge

// What the button of a start's page does. A start in a project that is there
// goes as it always did (`Fleet.sendNewWork`); here is all that makes, clones
// or adds its folder first (`projects begin`, 0.50), and what the button leads
// to while something is missing.

extension Fleet {
    /// The button at the words: it starts, makes, clones or adds; while
    /// something is missing it leads there, and without words that are needed
    /// it gives the keys to them.
    /// `stays`: what it starts goes on beside the page.
    func pressNewWork(stays: Bool = false) {
        let now = StartNow(self)
        guard startDraft.sent == nil, startDraft.making == nil else { return }
        if let step = now.scene.step { return go(on: step, now) }
        guard now.ready else {
            if now.asks, startDraft.empty { startDraft.askKeyboard() }
            return
        }
        guard let order = now.order, let host = now.computer else { return }
        if let begin = order.begin, begin.kind == .add, !now.begins {
            add(begin.folder, on: host)
        } else if let begin = order.begin, begin.start == nil {
            make(begin, on: host)
        } else {
            sendNewWork(stays: stays)
        }
    }

    /// A computer that adds no folder with a start adds it first, as it
    /// always did; then the words start in it.
    private func add(_ folder: String, on host: Computer) {
        let draft = startDraft
        let mine = UUID()
        let goals = draft.goals
        draft.making = mine
        draft.problem = nil
        Task {
            defer { if draft.making == mine { draft.making = nil } }
            @MainActor func stands() -> Bool {
                draft.sent == nil && draft.computer == host.id && draft.goals.same(as: goals)
            }
            do {
                try await host.projects.update(on: host) { try await $0.addProject(folder) }
                guard stands() else { return }
                guard let item = host.projects.group(of: folder)?.primary else { throw WorkspaceIssue.changed }
                draft.made(in: item, on: host.id, says: .added)
                draft.making = nil
                if !draft.empty { sendNewWork() }
            } catch {
                if stands() {
                    draft.problem = (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
                }
            }
        }
    }

    /// Open Folder… of a computer, from elsewhere than its page: the page on
    /// that computer, and over it its folders. What is written for something
    /// else waits there.
    func openFolder(on host: Computer) {
        startDraft.settle()
        if startDraft.ask.spot != .page, !startDraft.ask.idle { startDraft.leave() }
        startDraft.open()
        startDraft.choose(kind: .project, on: host.id)
        if startDraft.empty { startDraft.choose(host.projects.start(beside: host.selected), on: host.id) }
        openNewWork(keyboard: false)
        panel = .startFrom(.folders(host.id, .open))
    }

    // MARK: Made first

    /// Asks a computer for `order` until it answers. Over a line that was
    /// lost it is asked again with the same key as soon as there is another,
    /// which tells what became of it and does nothing twice.
    func ask(_ order: BeginOrder, key: String, of host: Computer) async throws -> Begun {
        try await ask(order.words(key: key), of: host, Begun.init)
    }

    /// The same for any words that do nothing twice under their key.
    func ask<Answer>(_ words: [String], of host: Computer, _ read: (ChatValue) -> Answer?) async throws -> Answer {
        let limit = ContinuousClock.now + .seconds(Starting.longest)
        var sent = false
        while computers.contains(where: { $0 === host }), ContinuousClock.now < limit {
            if host.canInteract {
                switch await host.projectAnswer(words) {
                case .success(let answer):
                    guard let told = read(answer) else { throw StartUnsure() }
                    return told
                case .failure(let why) where !why.unanswered: throw BridgeFailure.remote(why.words)
                case .failure: sent = true
                }
            }
            try await Task.sleep(for: .milliseconds(300))
        }
        throw sent ? StartUnsure() : BridgeFailure.disconnected
    }

    /// Makes, clones or adds without starting anything: the page stays, and
    /// stands on what is there then.
    private func make(_ order: BeginOrder, on host: Computer) {
        let draft = startDraft
        let mine = UUID()
        let (goals, computer) = (draft.goals, draft.ask.host)
        let key = draft.key(for: order)
        draft.making = mine
        draft.problem = nil
        Task {
            defer { if draft.making == mine { draft.making = nil } }
            // Something else may be chosen by then: this is no answer to that.
            @MainActor func stands() -> Bool {
                draft.sent == nil && draft.ask.host == computer && draft.goals.same(as: goals)
            }
            do {
                let begun = try await ask(order, key: key, of: host)
                draft.answered()
                guard begun.there else {
                    host.projects.refresh(on: host)
                    if stands(), case .clone(var clone)? = goals.other {
                        (clone.place.branch, clone.place.pull) = (order.branch, order.pull)
                        draft.follow(
                            StartComing(id: begun.id, folder: begun.folder, title: clone.place.name, clone: clone))
                    }
                    return
                }
                try? await host.projects.update(on: host) { try await $0.projects() }
                Task { await draft.facts.readPlaces(of: host) }
                guard stands() else { return }
                let item =
                    host.projects.item(begun.id, in: begun.folder)
                    ?? ProjectWorkspace(awaiting: begun.folder, named: order.title)
                draft.made(in: item, on: host.id, says: .init(begun, of: order.kind))
                if !begun.warning.isEmpty { notice = ReviewSource.visible(begun.warning) }
            } catch {
                if !(error is StartUnsure) { draft.answered() }
                guard stands() else { return }
                draft.problem =
                    error is StartUnsure
                    ? StartUnsure.words : (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
            }
        }
    }

    /// The start that goes with what is made, cloned or added.
    func begin(_ start: Starting, _ order: BeginOrder, key: String, on host: Computer) async throws
        -> StartedWorkspace
    {
        if !start.begun { start.asked = .now }
        startDraft.told()
        let begun = try await ask(order, key: key, of: host)
        start.begun = true
        startDraft.told()
        if order.kind == .clone, !begun.there {
            startDraft.facts.sent[key] = zip(order.start?.awaits ?? [], start.order.files).map { ($0.name, $1) }
            if let terminal = begun.terminal {
                startDraft.facts.keep(terminal, chat: nil, of: begun.id, on: host.id)
            }
        }
        guard let terminal = begun.terminal else {
            // Its folder is a project by now, but nothing started in it.
            guard begun.there else { throw StartUnsure() }
            try? await host.projects.update(on: host) { try await $0.projects() }
            let item =
                host.projects.item(begun.id, in: begun.folder)
                ?? ProjectWorkspace(awaiting: begun.folder, named: order.title)
            if let item { start.stands(in: item) }
            Task { await startDraft.facts.readPlaces(of: host) }
            throw BridgeFailure.remote(begun.warning.nilIfEmpty ?? StartUnsure.never)
        }
        return try StartedWorkspace(terminal, warning: begun.warning)
    }

    /// The pictures and files of a start's first message, which wait on this
    /// device until the computer has them: each goes there, and is told by the
    /// name it was announced under.
    func bringFiles(of start: Starting, to host: Computer) {
        let names = start.order.begin?.start?.awaits?.map(\.name) ?? []
        guard let key = start.key, !names.isEmpty else { return startDraft.done(start) }
        Task {
            for (file, name) in zip(start.order.files, names) {
                var tries = 0
                while true {
                    // Taken away, or closed: they wait for the next time.
                    guard computers.contains(where: { $0 === host }) else { return }
                    guard host.canInteract, let session = host.fileSession else {
                        try? await Task.sleep(for: .milliseconds(500))
                        continue
                    }
                    let why: Refusal
                    do {
                        let path = try await session.upload(file.bytes, name: file.name)
                        guard case .failure(let refusal) = await host.projectAnswer(["begin-file", key, name, path])
                        else { break }
                        why = refusal
                    } catch { why = Refusal(error) }
                    tries += 1
                    if why.unanswered || !host.canInteract || tries < 3 {
                        try? await Task.sleep(for: .milliseconds(500))
                        continue
                    }
                    notice = String(
                        localized:
                            "\(name) did not reach \(computerName(host)): \(ChatWords.sentences(why.words))")
                    break
                }
            }
            startDraft.done(start)
        }
    }

    // MARK: No project

    /// New work in no project on `host`, as the "+" there begins it: in
    /// `folder`, else in that of what was left half-written there, else in the
    /// home folder.
    func startLoose(on host: Computer, in folder: String? = nil) {
        startDraft.settle()
        startDraft.turn(toLooseOn: host.id, in: folder)
        if startDraft.empty { startDraft.unchoose(noted: host.projects.catalog?.lastStart != nil) }
        startDraft.opened = host.id
        openNewWork()
    }

    /// An agent or a Terminal in a folder that is no project's (`projects
    /// temp`), and its first message.
    func startLoose(_ start: Starting, in folder: String, task: String?, on host: Computer) async throws
        -> StartedWorkspace
    {
        let order = start.order
        var words = ["temp", folder]
        if !order.program.isEmpty {
            words += ["--agent", order.program] + order.choice
            if let task { words += ["--task", task] }
        }
        guard host.online else { throw BridgeFailure.disconnected }
        start.called = order.name
        start.asked = .now
        startDraft.told()
        // Where no agent takes the words they are its name.
        let name = order.asks ? "" : order.words.trimmingCharacters(in: .whitespacesAndNewlines)
        @MainActor func named(_ terminal: TerminalID) async {
            if !name.isEmpty { _ = try? await host.request(.rename(terminal, name)) }
        }
        // One of before opens a Terminal there, and knows no work in no project.
        if order.program.isEmpty, host.projects.catalog?.begins != true {
            guard case .opened(let terminal) = try await host.request(.open([], folder)), terminal != 0 else {
                throw WorkspaceIssue.check
            }
            await named(terminal)
            return try StartedWorkspace(terminal, warning: nil)
        }
        switch await host.projectAnswer(words) {
        case .success(let answer):
            guard let terminal = answer["terminal"]?.int.flatMap(TerminalID.init(exactly:)), terminal != 0 else {
                throw StartUnsure()
            }
            await named(terminal)
            return try StartedWorkspace(terminal, warning: answer["warning"]?.string)
        case .failure(let why) where why.unanswered: throw StartUnsure()
        case .failure(let why): throw BridgeFailure.remote(why.words)
        }
    }

    // MARK: What is missing

    /// Where the button leads while something is missing.
    func go(on step: StartScene.Step, _ now: StartNow) {
        let draft = now.draft
        let host = now.computer
        switch step {
        case .connecting: break
        case .connect: if let host { reconnect(host) }
        case .update: openUpdates(of: host)
        case .chooseProject: panel = .startFrom(.list)
        case .goTo: goToClone(now)
        case .find: find(now)
        case .findFolder: if let host { panel = .startFrom(.folders(host.id, .open)) }
        case .signIn: if let host { signInToGitHub(on: host) }
        case .tryAgain:
            if case .clone(let clone)? = draft.goals.other, let host {
                draft.facts.forget(clone.address, on: host.id)
            } else {
                now.turning?.tryAgain()
            }
        case .switchTo: switchTo(now)
        case .changeFolder:
            // Of work in no project the folder itself is chosen, not what it is put in.
            if now.goals.kind != .none {
                panel = .startFrom(.path)
            } else if let host {
                panel = .startFrom(.folders(host.id, .loose))
            }
        case .name, .changeName: draft.askKeyboard(name: true)
        case .clone: cloneNamed(now)
        // The button is the menu of them then.
        case .chooseAgent, .chooseFolder: break
        case .installGit: if let host { installGit(on: host) }
        case .showTerminal: showTurned()
        }
    }

    /// What stands beside the sentence, to be done besides.
    func act(_ act: StartScene.Act) {
        let now = StartNow(self)
        switch act {
        case .stop:
            guard case .coming(let coming)? = now.goals.other, let host = now.computer else { return }
            Task {
                guard let why = await stopClone(coming.id, on: host) else { return }
                if case .coming(coming)? = startDraft.goals.other { startDraft.problem = why }
            }
        case .details: break
        case .publish: if case .lost(let source)? = now.goals.other { askToPublish(source) }
        case .alreadyThere: if let host = now.computer { panel = .startFrom(.folders(host.id, .there)) }
        case .switchTo: switchTo(now)
        case .installGit: if let host = now.computer { installGit(on: host) }
        case .cloneHere: cloneTwin(now)
        }
    }

    /// The chat of the clone that the page stands on.
    private func goToClone(_ now: StartNow) {
        guard case .coming(let coming)? = now.goals.other, let host = now.computer,
            let terminal = host.projects.catalog?.coming.first(where: { $0.id.word == coming.id })?.terminal
        else { return }
        startDraft.settle()
        host.selectOpened(terminal)
    }

    /// Leads to what is there already: the words and all that was chosen for
    /// them go along, and nothing starts.
    private func switchTo(_ now: StartNow) {
        guard let host = now.computer else { return }
        switch now.goals.kind {
        case .none: if let item = now.looseProject { pageDraft.move(to: item, on: host.id) }
        case .new:
            if now.newIsTaken {
                if let path = now.newPath { stand(on: path, on: host) }
            } else if let twin = now.newTwin, let other = computers.first(where: { $0.id == twin.machine.id }) {
                stand(on: twin.root, on: other)
            }
        case .project:
            guard case .clone(let clone)? = now.goals.other else { return }
            switch now.cloneThere(clone) {
            case .project(let root, _)?: stand(on: root, on: host, about: now.about(clone))
            case .folder(let folder, _)?: stand(on: folder.folder, on: host, about: now.about(clone))
            default: break
            }
        }
    }

    /// The page stands on what is in this folder of a computer: a project of
    /// its list, however its path is written, or a folder that is none yet.
    /// `place`: whose branch or pull request led there.
    func stand(on path: String, on host: Computer, about place: RepositoryPlace? = nil, git: Bool? = nil) {
        let same = { (other: String) in other.lowercased() == path.lowercased() }
        if let item = host.projects.item(at: path) {
            if let place {
                pageDraft.move(to: item, about: place, on: host.id)
            } else {
                pageDraft.move(to: item, on: host.id)
            }
            return
        }
        if let coming = host.projects.catalog?.coming.first(where: { same($0.folder) }),
            let clone = StartClone(coming, nil)
        {
            let page = StartComing(id: coming.id.word, folder: coming.folder, title: coming.title, clone: clone)
            return pageDraft.choose(.coming(page), on: host.id)
        }
        let known = pageDraft.facts.places[host.id]?.folders.first { same($0.folder) }
        pageDraft.choose(
            .folder(StartFolder(path: known?.folder ?? path, repository: known?.repository, git: known?.git ?? git)),
            on: host.id)
    }

    /// The sheet over the page goes, whatever it stands on by now.
    func closeStart() {
        if case .startFrom? = panel { panel = nil }
    }

    /// A new project of the name that nothing was found for; without one its
    /// field asks for it.
    func nameNewWork(_ name: String) {
        if !name.isEmpty { startDraft.goals.new = StartNew(computer: StartNow(self).computer?.id, name: name) }
        choose(kind: .new)
    }

    /// "Clone It to …": the one of that name that another computer has.
    private func cloneTwin(_ now: StartNow) {
        guard let host = now.computer, let twin = now.newTwin, let place = twin.place else { return }
        // What stays behind is said of any folder, a project's or not.
        let from = StartSource(computer: twin.machine.id, root: twin.root, name: now.goals.new.trimmed)
        startDraft.choose(.clone(StartClone(place: place, from: from)), on: host.id)
    }

    /// An address that was written for a name.
    private func cloneNamed(_ now: StartNow) {
        guard let host = now.computer, let place = RepositoryPlace.pasted(now.goals.new.name) else { return }
        let typed = now.goals.new.trimmed
        startDraft.goals.new.name = ""
        startDraft.choose(.clone(StartClone(place: place, typed: typed)), on: host.id)
    }

    /// A project whose folder is gone: its computer looks for where it went.
    private func find(_ now: StartNow) {
        guard let host = now.computer, let source = now.source, pageDraft.making == nil else { return }
        let draft = pageDraft
        let mine = UUID()
        draft.making = mine
        Task {
            defer { if draft.making == mine { draft.making = nil } }
            let answer = await host.projectAnswer(["locate", source.root])
            guard draft.source?.root == source.root, draft.goals.kind == .project, newWork || turns != nil,
                pageDraft === draft
            else { return }
            guard case .success(let told) = answer else {
                if case .failure(let why) = answer { draft.problem = why.words }
                return
            }
            let found = told["found"]?.string
            let copies = (told["copies"]?.strings ?? []).filter { $0 != found }
            if let found, copies.isEmpty {
                await relocate(source, to: found, on: host)
            } else if found == nil, copies.isEmpty {
                // Nobody knows: the person says where it is.
                panel = .startFrom(.folders(host.id, .moved))
            } else {
                draft.fits = ([found].compactMap { $0 } + copies)
            }
        }
    }

    /// The project goes on in the folder it was moved to. `anyway`: also where
    /// its commits say that it may be another one.
    func relocate(_ source: ProjectWorkspace, to folder: String, on host: Computer, anyway: Bool = false) async {
        let draft = pageDraft
        switch await host.projectAnswer(["relocate", source.root, folder] + (anyway ? ["--anyway"] : [])) {
        case .success(let answer) where answer["differs"]?.string?.nilIfEmpty != nil:
            guard draft.source?.root == source.root else { return }
            draft.differs = (folder, answer["differs"]?.string ?? "")
        case .success:
            try? await host.projects.update(on: host) { try await $0.projects() }
            guard draft.goals.kind == .project, draft.goals.other == nil, draft.source?.root == source.root else {
                return
            }
            draft.choose(host.projects.group(of: folder)?.primary ?? host.projects.now(source), on: host.id)
        case .failure(let why): draft.problem = why.words
        }
    }

    /// Asks before a project is published. What would go with it that looks
    /// like a key is named first.
    private func askToPublish(_ source: StartSource) {
        guard let host = computers.first(where: { $0.id == source.computer }), startDraft.making == nil,
            let item = host.projects.group(of: source.root)?.primary
        else { return }
        let draft = startDraft
        let mine = UUID()
        draft.making = mine
        Task {
            defer { if draft.making == mine { draft.making = nil } }
            let answer = await host.projectAnswer(["publish", item.id.word])
            guard case .lost(source)? = draft.goals.other else { return }
            switch answer {
            case .success(let told):
                draft.publishes = StartPublishing(source: source, keys: told["secrets"]?.strings ?? [])
            case .failure(let why): draft.problem = why.words
            }
        }
    }

    /// A project that was published nowhere gets its repository on GitHub, on
    /// the computer that has it; then it can be cloned to the one chosen.
    func publish(_ source: StartSource, visible: Bool) {
        guard let host = computers.first(where: { $0.id == source.computer }), startDraft.making == nil else { return }
        let draft = startDraft
        let mine = UUID()
        draft.making = mine
        Task {
            defer { if draft.making == mine { draft.making = nil } }
            let answer = await host.projectAnswer(["publish", source.root, visible ? "public" : "private"])
            guard case .lost(source)? = draft.goals.other else { return }
            switch answer {
            case .success(let told):
                try? await host.projects.update(on: host) { try await $0.projects() }
                let place =
                    host.projects.group(of: source.root)?.primary?.repository
                    ?? told["github"]?.string.flatMap(RepositoryPlace.pasted)
                guard case .lost(source)? = draft.goals.other, let place, let computer = draft.computer else { return }
                draft.choose(.clone(StartClone(place: place, from: source)), on: computer)
            case .failure(let why): draft.problem = why.words
            }
        }
    }

    /// GitHub's own sign-in, in a Terminal of that computer.
    func signInToGitHub(on host: Computer) { run("gh auth login --hostname github.com", on: host) }

    private func installGit(on host: Computer) {
        guard let line = startDraft.facts.places[host.id]?.gitInstall, !line.isEmpty else { return }
        run(line, on: host)
    }

    /// A Terminal in the home folder of `host` that begins with `line`. What
    /// is written on the page waits.
    private func run(_ line: String, on host: Computer) {
        let shell = #"exec "${SHELL:-/bin/sh}" -l"#
        let home = startDraft.facts.places[host.id]?.home ?? ""
        startDraft.dropKeyboard()
        openWorkspace(
            on: host, of: "line", failure: { [startDraft] in startDraft.problem = $0.localizedDescription },
            open: { _ in
                let asked = Request.open(["/bin/sh", "-c", line + "; " + shell], home)
                guard case .opened(let id) = try await host.request(asked), id != 0 else { throw WorkspaceIssue.check }
                return id
            })
    }
}

extension StartScene.Note {
    init(_ begun: Begun, of kind: BeginOrder.Kind) {
        self =
            switch kind {
            case .new: !begun.git ? .madePlain : begun.commit ? .made : .madeUncommitted
            case .clone: .cloned
            case .add: .added
            }
    }
}

extension Projects {
    /// A project as it is listed now, by the id of its own folder, else by
    /// that folder.
    func item(_ id: String, in folder: String) -> ProjectWorkspace? {
        catalog?.workspaces.first { $0.id.word == id } ?? group(of: folder)?.primary
    }

    /// The project of the list that has this folder, however its path is written.
    func item(at path: String) -> ProjectWorkspace? {
        group(of: path)?.primary
            ?? told.lazy.compactMap(\.primary).first { $0.root.lowercased() == path.lowercased() }
    }
}

extension Starting {
    /// Its folder is a project by now: what was written for it goes in there.
    fileprivate func stands(in item: ProjectWorkspace) {
        if ask.goals.kind == .new { (ask.goals.new, ask.place) = (StartNew(computer: order.computer), .folder) }
        (ask.goals.kind, ask.goals.other, ask.goals.want) = (.project, nil, nil)
        (ask.computer, ask.source, ask.row) = (order.computer, item, nil)
    }
}

extension StartedWorkspace {
    /// One known by its Terminal, with what its computer said besides.
    init(_ terminal: TerminalID, warning: String?) throws {
        let told: [String: Any] = ["version": 1, "terminal": Int(terminal), "warning": warning ?? ""]
        self = try JSONDecoder().decode(Self.self, from: JSONSerialization.data(withJSONObject: told))
    }
}

extension StartClone {
    /// As a computer tells of a clone, whoever began it.
    init?(_ coming: ComingProject, _ order: BeginOrder?) {
        let typed = order?.address
        guard var place = typed.flatMap(RepositoryPlace.pasted) ?? coming.repository else { return nil }
        (place.branch, place.pull) = (order?.branch ?? place.branch, order?.pull ?? place.pull)
        self.init(place: place, typed: typed)
        // Where it went is where it goes again.
        (parent, leaf) = (FolderPath.above(coming.folder), FolderPath.name(coming.folder))
    }
}
