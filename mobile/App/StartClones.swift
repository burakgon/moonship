import Foundation
import MoonshipBridge

// A repository on its way to a computer (0.50): the page stands by it where nothing was
// written for it, else its chat does. Where it ends without its folder, that page comes
// back with everything that was written for it since.

extension Fleet {
    /// Stands by the clone the page is on, until its folder is a project, it
    /// failed, or was stopped.
    func follow(_ coming: StartComing, on host: Computer) async {
        let facts = startDraft.facts
        @MainActor func stands() -> Bool {
            if case .coming(coming)? = startDraft.goals.other { startDraft.computer == host.id } else { false }
        }
        while !Task.isCancelled, stands() {
            if host.canInteract {
                let told = await facts.readClone(coming.id, on: host)
                guard !Task.isCancelled, stands() else { return }
                if let told, told.state == .failed { return await takeBack(coming, told, on: host) }
                if told == nil, !facts.stopping.contains(coming.id), host.canInteract {
                    // It knows it no more: there by now, or taken away elsewhere.
                    try? await host.projects.update(on: host) { try await $0.projects() }
                    guard !Task.isCancelled, stands() else { return }
                    if let item = host.projects.item(coming.id, in: coming.folder) {
                        startDraft.made(in: item, on: host.id, says: .cloned)
                        Task { await facts.readPlaces(of: host) }
                        return
                    }
                    if host.projects.catalog?.coming.contains(where: { $0.id.word == coming.id }) == false {
                        return startDraft.takeBack(coming.clone, words: [], on: host.id)
                    }
                }
            }
            try? await Task.sleep(for: .seconds(1))
        }
    }

    /// Stop beside "Cloning…". It is done once the computer says so; one that comes too
    /// late changes nothing. Why it was not stopped, where the computer says that.
    @discardableResult func stopClone(_ id: String, on host: Computer) async -> String? {
        let facts = startDraft.facts
        guard facts.stopping.insert(id).inserted else { return nil }
        defer { facts.stopping.remove(id) }
        switch await host.projectAnswer(["coming-stop", id]) {
        case .success(let answer):
            if answer["late"]?.bool != true, case .coming(let coming)? = startDraft.goals.other, coming.id == id,
                startDraft.computer == host.id
            {
                await takeBack(coming, CloneProgress(answer), on: host)
            } else {
                // Its chat goes, and the list brings its page.
                host.projects.refresh(on: host)
            }
            return nil
        case .failure(let why): return why.unanswered ? nil : why.words
        }
    }

    // MARK: Its page comes back

    /// The page of that very clone again, with all that was written for it: what waited in
    /// its chat, in order, what was not sent yet there, and the files. `told`: how it ended.
    private func takeBack(_ coming: StartComing, _ told: CloneProgress?, on host: Computer) async {
        let facts = startDraft.facts
        let entry = host.projects.catalog?.coming.first { $0.id.word == coming.id }
        var clone = coming.clone
        // Stopped, nothing went wrong.
        clone.failed = told?.why.nilIfEmpty ?? entry?.why.nilIfEmpty
        clone.detail = told?.detail.nilIfEmpty ?? entry?.detail.nilIfEmpty
        let start = told?.order?.start
        var words = told?.said ?? []
        if words.isEmpty, let first = start?.words, !first.isEmpty { words = [first] }
        // Those of the order that are on this device still need no way back.
        let sent = entry.flatMap { facts.sent[$0.key] }
        var files = (sent ?? []).map(\.file)
        var missing = [KeptFile]()
        let there = (told?.attached ?? []).filter { file in sent?.contains { $0.name == file.name } != true }
        if sent == nil {
            // One that never came there is named.
            missing = (start?.awaits ?? []).filter { one in !there.contains { $0.name == one.name } }
                .map { KeptFile(Attachment(bytes: Data(), name: $0.name)) }
        }
        var paths = there.map { (name: $0.name, path: $0.path) }
        if let chat = facts.chat(of: coming.id, on: host.id) {
            let left = await ChatWriting.of(chat).takeAway(after: words)
            words = left.words
            files += left.files
            missing += left.missing
            paths += left.there
        }
        startDraft.takeBack(
            clone, words: words.filter { ChatAsk.words($0) != nil }, files: files, missing: missing, on: host.id)
        facts.back.insert(coming.id)
        // The other files are read where they lie: their computer keeps them until then.
        if !paths.isEmpty { await startDraft.target().take(paths.map { reads($0.path, $0.name, on: host) }).value }
        await done(with: coming.id, on: host)
    }

    private func reads(_ path: String, _ name: String, on host: Computer) -> () async throws -> Attachment {
        {
            do {
                guard let session = host.fileSession else { throw BridgeFailure.disconnected }
                return Attachment(bytes: try await session.download(path, limit: 64 << 20), name: name)
            } catch {
                let from = NameWords.from(self.computerName(host))
                throw BridgeFailure.remote(
                    String(localized: "“\(name)” did not come back from \(from). Choose it again."))
            }
        }
    }

    /// The page has all of it: the computer keeps it no longer.
    private func done(with id: String, on host: Computer) async {
        _ = await host.projectAnswer(["coming-done", id])
        host.projects.refresh(on: host)
    }

    /// The row of a clone that is on its way: its chat, or the page that
    /// stands on it; of one that failed the page comes back with everything
    /// that was written for it.
    func open(_ coming: ComingProject, on host: Computer) {
        if coming.state != .failed, let terminal = coming.terminal {
            host.selectOpened(terminal)
        } else {
            Task { await openPage(of: coming, on: host) }
        }
    }

    /// `chatGone`: the page stands where its chat was looked at. That is not
    /// there any more, so the list is behind the page, and not the Terminal
    /// that its computer has in front now, which nobody asked for.
    private func openPage(of coming: ComingProject, on host: Computer, chatGone: Bool = false) async {
        let facts = startDraft.facts
        let id = coming.id.word
        // It came back already, and the computer has not heard that: nothing comes twice.
        if facts.back.contains(id) {
            openNewWork(keyboard: false)
            if chatGone { startDraft.back = .list }
            return await done(with: id, on: host)
        }
        guard facts.opening.insert(id).inserted else { return }
        defer { facts.opening.remove(id) }
        let told = await facts.readClone(id, on: host)
        guard told != nil || coming.state != .failed else {
            // Its computer has what was written for it, and did not answer: it stays there
            // with its row, for a page that came without it would take it away unread.
            return host.online ? host.projects.refresh(on: host) : reconnect(host)
        }
        guard let clone = StartClone(coming, told?.order) else { return }
        let page = StartComing(id: id, folder: coming.folder, title: coming.title, clone: clone)
        // What was begun elsewhere meanwhile is left alone.
        startDraft.settle()
        startDraft.leave()
        startDraft.choose(.coming(page), on: host.id)
        if let order = told?.order, let start = order.start {
            startDraft.place = order.place == "folder" ? .folder : .main
            choose(start, on: host)
        }
        openNewWork(keyboard: false)
        if chatGone { startDraft.back = .list }
        if coming.state == .failed { await takeBack(page, told, on: host) }
    }

    /// Who was to do it, and with what.
    private func choose(_ start: BeginOrder.Start, on host: Computer) {
        let its = host.agentProfiles?.first { profile in
            [true, false].contains { AgentStarts.program(profile, chat: $0) == start.agent }
        }
        let chat = start.agent.hasPrefix("chat:")
        startDraft.choose(agent: its?.id ?? (chat ? String(start.agent.dropFirst(5)) : start.agent))
        if !start.agent.isEmpty { startDraft.chat = chat }
        startDraft.model = start.model.map { ModelSelection(id: $0, effort: start.effort ?? "") }
    }

    // MARK: Where its chat was

    /// What a computer lists as on its way now, after `before`. Of one that ended the page
    /// comes in front where its chat was looked at: who went on to something else is left
    /// there, and its row gives the page back.
    func listed(_ coming: [ComingProject], after before: [ComingProject], on host: Computer) {
        let facts = startDraft.facts
        facts.listed(coming, after: before, there: Set(host.terminals.keys), on: host.id)
        for one in coming {
            guard let terminal = one.terminal else { continue }
            facts.keep(terminal, chat: host.layout.chats[terminal], of: one.id.word, on: host.id)
        }
        for one in coming where one.state == .failed {
            let stood = before.first { $0.id == one.id }.flatMap { $0.state == .failed ? nil : $0.terminal }
            let gone = facts.gone.flatMap { $0.id == one.id.word && $0.computer == host.id ? $0 : nil }
            guard stood != nil || gone != nil else { continue }
            if gone != nil { facts.gone = nil }
            guard current === host, showsDetail, host.selected == (gone.map(\.beside) ?? stood) else { continue }
            Task { await openPage(of: one, on: host, chatGone: true) }
        }
    }

    /// Terminals have left a computer, `front` in front until then. One that a clone was to
    /// go on in left before the list says why.
    func left(_ gone: [Terminal], front: TerminalID?, on host: Computer) {
        let facts = startDraft.facts
        for terminal in gone {
            guard let id = facts.clone(at: terminal.id, on: host.id) else { continue }
            facts.keep(terminal.id, chat: terminal.openChat?.writing.chat, of: id, on: host.id)
            if front == terminal.id, current === host, showsDetail {
                facts.gone = .init(computer: host.id, id: id, beside: host.selected)
            }
        }
        // With the last session of its project closed there is that project's page, and not another
        // project's session that nobody asked for. What was asked for meanwhile comes in front of it.
        guard let front, gone.contains(where: { $0.id == front }), facts.clone(at: front, on: host.id) == nil,
            current === host, showsDetail, !opensSession, let root = host.projects.row(for: front)?.workspace?.root,
            !host.projects.leaving.contains(root), !host.projects.opens(in: root, among: Set(host.terminals.keys)),
            let item = host.projects.group(of: root)?.primary, !item.isArchived
        else { return }
        openPage(of: item, on: host)
        startDraft.back = .list
    }
}

extension ChatWriting {
    /// What stands here and was not sent.
    fileprivate struct Left {
        var words: [String]
        var files: [Attachment], missing: [KeptFile]
        /// Those that a window put in: they are on the computer.
        var there = [(name: String, path: String)]()

        mutating func add(_ words: String, inPlaceOf was: String? = nil) {
            if let was, let at = self.words.firstIndex(of: was) {
                self.words[at] = words
            } else {
                self.words.append(words)
            }
        }

        mutating func add(_ extras: ChatDraftExtras) {
            there += extras.files.compactMap { file in
                file["path"]?.string.map { (file["name"]?.string ?? FolderPath.name($0), $0) }
            }
        }
    }

    /// Takes all of it away, after what the chat had by itself, `said`: one that was being
    /// changed stands in the place of what it was. The field is empty then.
    fileprivate func takeAway(after said: [String]) async -> Left {
        var left = Left(words: said, files: attached, missing: missing)
        for entry in outbox {
            left.add(entry.extras?.quoted(entry.typed) ?? entry.typed, inPlaceOf: entry.was)
            if let extras = entry.extras { left.add(extras) }
            for (name, file) in zip(entry.chosen ?? [], await ChatOutbox.files(of: entry)) {
                if let file {
                    left.files.append(file)
                } else {
                    left.missing.append(KeptFile(Attachment(bytes: Data(), name: name)))
                }
            }
        }
        left.add(extras.quoted(text), inPlaceOf: editing?.text)
        left.add(extras)
        if let editing { left.add(editing.before) }
        for entry in outbox { ChatOutbox.forget(entry) }
        (text, extras, attached, missing, outbox, editing) = ("", ChatDraftExtras(), [], [], [], nil)
        return left
    }
}
