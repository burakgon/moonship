import MoonshipBridge
import SwiftUI

/// Where a computer's conversations belong: the folders of its projects, and
/// the project of the workspace on screen.
struct ConversationPlaces {
    struct Project {
        let root: String
        /// Its root and the folders of its workspaces.
        let folders: [String]
        let name: String
    }

    let projects: [Project]
    /// The root of the project in front.
    let front: String?
    var frontName: String? { projects.first { $0.root == front }?.name }

    /// The folder itself or one below it: `/w/orbit` holds `/w/orbit/src`, not `/w/orbit-old`.
    private static func holds(_ place: String, _ folder: String) -> Bool {
        folder == place || folder.hasPrefix(place.hasSuffix("/") ? place : place + "/")
    }

    /// One of the folders of the project in front holds it.
    func inFront(_ folder: String) -> Bool {
        guard let front, let project = projects.first(where: { $0.root == front }) else { return false }
        return project.folders.contains { Self.holds($0, folder) }
    }

    /// Its project's name: of the nearest project that holds it, else the
    /// last part of its own folder.
    func name(of folder: String) -> String {
        let nearest = projects.flatMap { project in
            project.folders.filter { Self.holds($0, folder) }.map { (depth: $0.utf8.count, name: project.name) }
        }.max { $0.depth < $1.depth }
        return nearest?.name ?? (folder as NSString).lastPathComponent
    }
}

extension ConversationPlaces {
    /// A computer's projects as it lists them now, the one of the workspace
    /// on screen in front.
    @MainActor init(_ host: Computer) {
        var order = [String]()
        var found = [String: (folders: [String], item: ProjectWorkspace)]()
        for item in host.projects.catalog?.workspaces ?? [] {
            if found[item.root] == nil {
                order.append(item.root)
                found[item.root] = ([item.root], item)
            }
            found[item.root]?.folders.append(item.folder)
        }
        projects = order.compactMap { root in
            found[root].map { Project(root: root, folders: $0.folders, name: host.projects.projectName(for: $0.item)) }
        }
        front = host.projects.row(for: host.selected)?.workspace?.root
    }
}

/// The rows of the sheet: those of the project in front first, then the
/// others, each newest first as the computer tells.
struct ResumeRows {
    let here: [Conversation]
    let others: [Conversation]
    var isEmpty: Bool { here.isEmpty && others.isEmpty }

    /// What is typed is found in the title, the agent, the project's name and
    /// the folder, every word of it, as the list's search finds a workspace.
    init(_ conversations: [Conversation], places: ConversationPlaces, query: String) {
        let found = Self.found(conversations, places: places, query: query)
        here = found.filter { places.inFront($0.folder) }
        others = found.filter { !places.inFront($0.folder) }
    }

    /// Those that what is typed finds, in the computer's order: newest first.
    static func found(_ conversations: [Conversation], places: ConversationPlaces, query: String) -> [Conversation] {
        let search = CommandSearch(query)
        return conversations.filter { talk in
            let around = [AgentName.title(talk.agent), places.name(of: talk.folder), talk.folder]
            return search.score(talk.title, around.joined(separator: " ")) != nil
        }
    }

    /// The last ones of a project to go on with, newest first. One that is
    /// open stands in the list of the workspaces already, and one that runs
    /// elsewhere is not started twice.
    static func resting(_ all: [Conversation], in root: String, places: ConversationPlaces, most: Int = 20)
        -> [Conversation]
    {
        let places = ConversationPlaces(projects: places.projects, front: root)
        return Array(all.lazy.filter { $0.terminal == nil && !$0.running && places.inFront($0.folder) }.prefix(most))
    }

    /// Those that `agent` can go on with in `folder` in the place of a chat in
    /// which nothing was said yet (0.55), newest first: none that is open, runs
    /// elsewhere or went on as another since. `whole`: what is under that
    /// folder is of it too, as in a project's.
    static func instead(
        _ all: [Conversation], of agent: String, in folder: String, whole: Bool, most: Int = 6
    ) -> [Conversation] {
        let agent = ChatStart.agent(agent)
        guard folder.hasPrefix("/"), !agent.isEmpty else { return [] }
        let under = folder.hasSuffix("/") ? folder : folder + "/"
        return Array(
            all.lazy.filter { talk in
                talk.chat && talk.terminal == nil && !talk.running && talk.wentOn == nil
                    && ChatStart.agent(talk.agent) == agent
                    && (SourceFile.same(talk.folder, folder) || whole && talk.folder.hasPrefix(under))
            }.prefix(most))
    }
}

/// What a press on a conversation does.
enum ResumePress: Equatable {
    /// Its tab: it is open in one already, and nothing is started.
    case show(TerminalID)
    /// Nothing: the computer's sentence says why.
    case refuse(String)
    /// It goes on in a new tab, as a chat or in a Terminal.
    case resume(chat: Bool)

    /// The computer's own sentence for one that a program outside Moonship has.
    static let running = "This conversation is running outside Moonship. Resume it once it has ended there."

    /// As a chat where the computer says it can, unless a Terminal is asked
    /// for. An open one whose tab the phone does not have (`shown` says no)
    /// is asked for again: the computer answers with the Terminal that has
    /// it, and never starts it twice.
    init(_ talk: Conversation, chat: Bool? = nil, shown: (TerminalID) -> Bool = { _ in true }) {
        if let terminal = talk.terminal, shown(terminal) {
            self = .show(terminal)
        } else if talk.elsewhere {
            self = .refuse(Self.running)
        } else {
            self = .resume(chat: talk.chat && chat != false)
        }
    }

    /// A press goes on with it as a chat: a Terminal can be asked for instead,
    /// but not for one that is only a chat.
    static func offersTerminal(_ talk: Conversation) -> Bool {
        talk.chat && talk.terminal == nil && !talk.running && !talk.journal
    }
}

enum ResumeCopy {
    /// A refusal in the phone's language: the computer's sentence where the
    /// table of its words has it, else as it came.
    static func message(_ error: any Error, words: ChatWords = .shared) -> String {
        if case BridgeFailure.remote(let reason) = error { return words.local(reason) }
        return error.localizedDescription
    }

    static func message(_ sentence: String, words: ChatWords = .shared) -> String { words.local(sentence) }
}

/// How long ago a conversation was last used, or since when an agent is as
/// it is, in the window's short words.
enum ConversationAge {
    private static func minutes(_ used: UInt64, _ now: Date) -> Int {
        let ago = (now.timeIntervalSince1970 * 1000 - Double(used)) / 60_000
        // A clock a little ahead of this one's is not in the future.
        return max(1, Int(ago.isFinite ? min(ago, Double(Int32.max)) : 1))
    }

    /// "12m", "3h", "2d", "5w"; "12 dk", "3 sa", "2 gün", "5 hf".
    static func words(used: UInt64, now: Date = .now, bundle: Bundle = .main) -> String {
        words(minutes: minutes(used, now), bundle: bundle)
    }

    /// The same for `seconds`, and "now" ("şimdi") under a minute. `weeks`
    /// off: in days, however many those are, as the list tells it.
    static func words(seconds: Int, weeks: Bool = true, bundle: Bundle = .main) -> String {
        seconds < 60
            ? String(localized: "now", bundle: bundle) : words(minutes: seconds / 60, weeks: weeks, bundle: bundle)
    }

    private static func words(minutes: Int, weeks: Bool = true, bundle: Bundle) -> String {
        switch minutes {
        case ..<60: String(localized: "\(minutes)m", bundle: bundle)
        case ..<1440: String(localized: "\(minutes / 60)h", bundle: bundle)
        case _ where !weeks || minutes < 10080: String(localized: "\(minutes / 1440)d", bundle: bundle)
        default: String(localized: "\(minutes / 10080)w", bundle: bundle)
        }
    }

    /// The same, said whole: "12 minutes".
    static func spoken(used: UInt64, now: Date = .now) -> String { spoken(minutes: minutes(used, now)) }

    static func spoken(seconds: Int, weeks: Bool = true) -> String {
        seconds < 60 ? String(localized: "now") : spoken(minutes: seconds / 60, weeks: weeks)
    }

    private static func spoken(minutes: Int, weeks: Bool = true) -> String {
        let units: Set<Duration.UnitsFormatStyle.Unit> = [.days, .hours, .minutes]
        return Duration.seconds(minutes * 60).formatted(
            .units(allowed: weeks ? units.union([.weeks]) : units, width: .wide, maximumUnitCount: 1))
    }
}

/// A computer's conversations as last read: for the sheet, and quietly for
/// the list's search.
@MainActor @Observable
final class ComputerConversations {
    private(set) var rows: [Conversation]?
    private(set) var failure: String?
    private(set) var reading = false
    @ObservationIgnored private var task: Task<Void, Never>?
    @ObservationIgnored private var readAt: ContinuousClock.Instant?

    /// Whether the sheet reads now: anew when it opens, then again only where
    /// nothing is there and no read is on its way, as after a lost connection
    /// or a new bridge; and only where the computer can be asked.
    nonisolated static func reads(opening: Bool, askable: Bool, rows: Bool, reading: Bool) -> Bool {
        askable && (opening || (!rows && !reading))
    }

    /// Reads them anew. What was read stays until the answer comes; a
    /// failure goes at once, so that the waiting sign stands meanwhile.
    func read(on host: Computer) {
        guard host.resumes, host.canInteract, let bridge = host.bridge else { return }
        task?.cancel()
        reading = true
        if rows == nil { failure = nil }
        task = Task { [weak self, weak host] in
            let result: Result<[Conversation], any Error>
            do { result = .success(try await bridge.conversations()) } catch { result = .failure(error) }
            guard let self, let host, !Task.isCancelled, host.bridge === bridge else { return }
            reading = false
            task = nil
            switch result {
            case .success(let rows):
                self.rows = rows
                failure = nil
                readAt = .now
            case .failure(let error):
                rows = nil
                failure = ResumeCopy.message(error)
            }
        }
    }

    /// Reads them for the list's search: once, and again when it is used
    /// anew after a minute.
    func freshen(on host: Computer) {
        if reading || readAt.map({ $0.duration(to: .now) < .seconds(60) }) == true { return }
        read(on: host)
    }

    /// What a resume answered, before the computer's list says so: the
    /// Terminal that has it.
    func opened(_ talk: Conversation, in terminal: TerminalID) {
        rows = rows?.map {
            $0.key != talk.key
                ? $0
                : Conversation(
                    agent: $0.agent, id: $0.id, title: $0.title, folder: $0.folder, used: $0.used, chat: $0.chat,
                    running: $0.running, terminal: terminal, journal: $0.journal, wentOn: $0.wentOn,
                    profile: $0.profile)
        }
    }

    func disconnect() {
        task?.cancel()
        task = nil
        rows = nil
        failure = nil
        reading = false
        readAt = nil
    }
}

extension Computer {
    /// It lists its agents' conversations and resumes one.
    var resumes: Bool { profile.mode == .moonship && projects.catalog?.conversations == true }
}

extension Fleet {
    /// Goes on with a conversation: in the tab that has it, or in a new tab in
    /// its folder, shown as a new workspace is; one that runs elsewhere starts
    /// nothing. `refused` says why not, and the list is read again. `instead`
    /// is a chat in which nothing was said: it closes once the other is there,
    /// unless something was written in it meanwhile.
    func resume(
        _ talk: Conversation, on host: Computer, chat: Bool? = nil, insteadOf untouched: Terminal? = nil,
        refused: @escaping (String) -> Void
    ) {
        switch ResumePress(talk, chat: chat, shown: { host.terminals[$0] != nil }) {
        case .show(let terminal):
            panel = nil
            select(host, terminal)
        case .refuse(let sentence):
            refused(ResumeCopy.message(sentence))
            host.conversations.read(on: host)
        case .resume(let asChat):
            openWorkspace(
                on: host, chat: asChat, failure: { refused(ResumeCopy.message($0)) },
                open: { bridge in
                    do {
                        let terminal = try await bridge.resume(talk, chat: asChat)
                        host.conversations.opened(talk, in: terminal)
                        return terminal
                    } catch {
                        host.conversations.read(on: host)
                        throw error
                    }
                },
                opened: { _ in
                    guard let untouched, host.terminals[untouched.id] === untouched, !untouched.holdsWords,
                        untouched.openChat?.isUntouched == true
                    else { return }
                    host.perform(.close(untouched.id, []))
                })
        }
    }
}
