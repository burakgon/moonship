import Foundation
import MoonshipBridge

// What an "@" names beside the files of its folder: the other conversations of the same computer, open and
// closed, its projects, and its agents where nothing else begins so. Each stands in the words as what it is
// called and how it is reached, so that whoever reads them can do something with it. The window has the same
// (`app/talk/others.rs`).

/// All of it that is known for a field, on the computer its words go to.
struct FieldOthers: Equatable {
    /// A name, and how it is compared with what is typed: made once and not at each letter.
    struct Called: Equatable {
        let name: String
        private let folded: String

        init(_ name: String) { (self.name, folded) = (name, FieldOthers.folded(name)) }

        fileprivate func has(_ typed: String) -> Bool { typed.isEmpty || folded.contains(typed) }

        /// How near it is to what was typed, as those of files are, but for letters that only stand in order:
        /// every sentence has them.
        fileprivate func near(_ typed: String) -> Int? {
            if folded.hasPrefix(typed) { return folded.count == typed.count ? ChatFiles.whole : ChatFiles.begins }
            return folded.contains(typed) ? ChatFiles.inName : nil
        }
    }

    struct Talk: Equatable {
        let called: Called
        let talk: FieldTalk
        /// What its project is called.
        let project: String
        /// When it was used last, in milliseconds since 1970.
        let used: UInt64
        let isOpen: Bool

        init(_ talk: FieldTalk, project: String, used: UInt64, isOpen: Bool) {
            called = Called(talk.name)
            (self.talk, self.project, self.used, self.isOpen) = (talk, project, used, isOpen)
        }
    }

    struct Project: Equatable {
        let called: Called
        let folder: String

        init(_ name: String, _ folder: String) { (called, self.folder) = (Called(name), folder) }
    }

    struct Agent: Equatable {
        let called: Called
        /// How a command calls it, and the program its mark goes by.
        let id, program: String

        init(_ title: String, id: String, program: String) {
            (called, self.id, self.program) = (Called(title), id, program)
        }

        /// How a message says it.
        var words: String { "“\(called.name)” (moonship ask \(id))" }
    }

    /// The most conversations and projects of the list, and how many files stand before them where nothing is
    /// typed yet.
    private static let talks = 5, projects = 3, first = ChatFiles.most - talks

    /// The one used last first.
    var talks = [Talk]()
    var projects = [Project]()
    var agents = [Agent]()
    /// The computer has yet to tell of its conversations.
    var isComing = false

    fileprivate static func folded(_ words: String) -> String {
        CommandSearch.normalize(words).precomposedStringWithCanonicalMapping
    }

    /// What is offered for what was `typed`: the files whose name has it, then the conversations and the projects,
    /// then the files that only have its letters, and agents where nothing else begins so. Past a blank only what
    /// has all of it. `files`: as they were found for it, with how near each is.
    func rows(_ files: [ChatFiles.Near], for typed: String, now: Date = .now) -> [FieldSuggestions.Row] {
        let typed = Self.folded(typed)
        // Those that were used last stay first among those as near.
        func nearest<One>(_ all: [One], _ most: Int, _ called: KeyPath<One, Called>) -> [(rank: Int, one: One)] {
            let found = all.enumerated().compactMap { place, one in
                one[keyPath: called].near(typed).map { (rank: $0, place: place, one: one) }
            }
            return found.sorted { ($0.rank, $0.place) < ($1.rank, $1.place) }.prefix(most).map { ($0.rank, $0.one) }
        }
        let talks = nearest(self.talks, Self.talks, \.called)
        let projects = typed.isEmpty ? [] : nearest(self.projects, Self.projects, \.called)
        let begins = (files.map(\.rank) + talks.map(\.rank) + projects.map(\.rank)).contains { $0 <= ChatFiles.begins }
        let agents = agents.filter { agent in
            guard !typed.isEmpty, !begins else { return false }
            return [agent.called, Called(agent.id)].contains { $0.near(typed).map { $0 <= ChatFiles.begins } == true }
        }
        .prefix(Self.projects)
        var most = max(0, ChatFiles.most - talks.count - projects.count - agents.count)
        if typed.isEmpty, !talks.isEmpty || isComing { most = min(most, Self.first) }
        let near = files.prefix(most)
        func rows(_ files: some Sequence<ChatFiles.Near>) -> [FieldSuggestions.Row] {
            files.map { .init(name: $0.path, isFile: true) }
        }
        return rows(near.filter { $0.rank <= ChatFiles.has }) + talks.map { $0.one.row(now) }
            + projects.map { project in
                .init(
                    name: project.one.called.name, about: FolderPath.short(project.one.folder), sign: .folder,
                    end: String(localized: "Project"), puts: FieldNames.at(project.one.folder))
            } + rows(near.filter { $0.rank > ChatFiles.has })
            + agents.map { agent in
                .init(
                    name: agent.called.name, sign: .agent(agent.program), end: String(localized: "Agent"),
                    puts: agent.words)
            }
    }

    /// Whether anything of it goes on from words that are finished: a name with them in it stays asked for.
    func any(with words: String) -> Bool {
        let words = Self.folded(words)
        return isComing || talks.contains { $0.called.has(words) } || projects.contains { $0.called.has(words) }
            || agents.contains { $0.called.has(words) }
    }
}

extension FieldOthers.Talk {
    fileprivate func row(_ now: Date) -> FieldSuggestions.Row {
        let open = String(localized: "conversation.open", defaultValue: "Open")
        return .init(
            name: talk.name, about: project, sign: .agent(talk.agent),
            end: isOpen ? open : ConversationAge.words(used: used, now: now), puts: talk.words)
    }
}

extension FieldOthers {
    /// All that words can name on a computer: without the conversation of `own`, in which they are written, and
    /// without the project at `root`, whose files stand there already.
    @MainActor init(on host: Computer, but own: TerminalID?, root: String?) {
        let places = ConversationPlaces(host)
        let told = host.conversations.rows ?? []
        isComing = host.conversations.reading && host.conversations.rows == nil
        var seen = Set<String>()
        var talks = [Talk]()
        func add(_ name: String, _ agent: String, _ session: String, in project: String, _ used: UInt64, open: Bool) {
            let talk = FieldTalk(name: ReviewSource.visible(name), on: nil, agent: agent, session: session)
            talks.append(Talk(talk, project: project, used: used, isOpen: open))
        }
        // Those open in its tabs are known at once, and called as the list calls them.
        let used = Dictionary(told.map { ($0.agent + " " + $0.id, $0.used) }, uniquingKeysWith: max)
        for (id, session) in host.layout.talks.merging(host.layout.chats, uniquingKeysWith: { $1 }) {
            guard let program = host.facts[id].flatMap(AgentName.maker)?.program else { continue }
            let agent = program == "agy" ? "antigravity" : program
            guard seen.insert(agent + " " + session).inserted, id != own else { continue }
            let project = host.projects.row(for: id)?.workspace.map { host.projects.projectName(for: $0) } ?? ""
            add(host.called(id), agent, session, in: project, used[agent + " " + session] ?? .max, open: true)
        }
        // Its own is known by its name alone: which agent has it may not be told yet.
        let here = own.flatMap { host.layout.chats[$0] ?? host.layout.talks[$0] }
        for one in told where one.chat && one.id != here && !seen.contains(one.key) {
            let open = one.terminal.flatMap { host.terminals[$0] == nil ? nil : $0 }
            guard open == nil || open != own else { continue }
            let name = open.map { host.called($0) } ?? one.title
            add(name, one.agent, one.id, in: places.name(of: one.folder), one.used, open: open != nil)
        }
        self.talks = talks.sorted { ($0.used, $1.talk.session) > ($1.used, $0.talk.session) }
        projects = places.projects.filter { $0.root != root }.map { Project($0.name, $0.root) }
        agents = (host.agentProfiles ?? []).filter { !$0.hidden }.map { Agent($0.title, id: $0.id, program: $0.agent) }
    }
}

extension Fleet {
    /// The way to a conversation that words name, from a chat on `host`.
    func way(to talk: FieldTalk, from host: Computer) -> () -> Void {
        { [weak self, weak host] in
            guard let self, let host else { return }
            let there = talk.on.map { name in self.computers.first { $0.profile.name == name } } ?? host
            guard let there else {
                notice = String(localized: "\(talk.on ?? "") is none of your computers.")
                return
            }
            open(talk, on: there)
        }
    }

    /// Goes to a conversation: to its tab, or it goes on in a new one, as from the list's search.
    private func open(_ talk: FieldTalk, on host: Computer) {
        let tabs = host.layout.talks.merging(host.layout.chats) { $1 }
        if let id = tabs.first(where: { $0.value == talk.session && host.terminals[$0.key] != nil })?.key {
            return select(host, id)
        }
        let before = currentTerminal
        Task {
            guard host.resumes, let bridge = host.bridge else { return show(host) }
            do {
                let all = try await bridge.conversations()
                // They went elsewhere meanwhile.
                guard currentTerminal === before else { return }
                guard let one = all.first(where: { $0.agent == talk.agent && $0.id == talk.session }) else {
                    notice = String(localized: "“\(talk.name)” is no longer among the conversations.")
                    return
                }
                resume(one, on: host) { self.notice = $0 }
            } catch {
                notice = ResumeCopy.message(error)
            }
        }
    }
}
