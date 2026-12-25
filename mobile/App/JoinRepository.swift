import MoonshipBridge
import SwiftUI

extension Projects {
    /// The repositories of its project that the work `item` has no branch in,
    /// in the project's order. None for the project's own row, nor on a
    /// computer that keeps one for each project.
    func lacking(_ item: ProjectWorkspace) -> [ProjectRepository] {
        guard catalog?.holdsRepositories == true, !item.isProject,
            let own = group(of: item.root)?.primary, own.isProject
        else { return [] }
        // A row that tells of none has the project's own.
        let has = Set(item.repos.isEmpty ? [item.root] : item.repos.map(\.source))
        return own.repos.filter { !$0.isMissing && !has.contains($0.source) }
    }
}

extension ProjectRepository {
    /// A path in it as an agent finds it from the folder it began in. That can
    /// be another one's than the first, as after `cd ../server`: `home` is
    /// that one.
    func path(_ inside: String, from home: ProjectRepository?) -> String {
        guard let home, home.at != "." else { return path(inside) }
        let way = Joins.way(to: folder, from: home.folder)
        return way.isEmpty ? inside : way + "/" + inside
    }
}

/// Gives a piece of work one more of its project's repositories: the same
/// branch there, in a folder beside its others. It goes on wherever its
/// person is meanwhile, and says at the list's foot what came of it.
@MainActor @Observable
final class Joins {
    private struct Key: Hashable { let work, repository: ProjectID }

    @ObservationIgnored private unowned let host: Computer
    /// Those on their way: they are not offered twice.
    private var asked = Set<Key>()

    init(_ host: Computer) { self.host = host }

    /// What the work `item` can still be given.
    func offer(_ item: ProjectWorkspace) -> [ProjectRepository] {
        guard host.canInteract else { return [] }
        return host.projects.lacking(item).filter { !asked.contains(Key(work: item.id, repository: $0.id)) }
    }

    func join(_ one: ProjectRepository, to item: ProjectWorkspace, marking: ListMarking) {
        let key = Key(work: item.id, repository: one.id)
        guard let bridge = host.bridge, asked.insert(key).inserted else { return }
        Task { [weak self, weak host] in
            // That it goes on is said once it does for longer than a moment.
            let slow = Task {
                try? await Task.sleep(for: .milliseconds(500))
                guard !Task.isCancelled else { return }
                let words = String(localized: "Adding \(ReviewSource.visible(one.name))…")
                marking.said = .init(words: words, undo: nil, lasts: true)
            }
            do {
                let joined = try await bridge.join(one.id, to: item.id)
                slow.cancel()
                marking.said = host.map { Self.news(joined, of: item, on: $0) }
            } catch {
                slow.cancel()
                marking.said = .init(words: ChatWords.sentences(Refusal(error.onceSent).words), undo: nil)
            }
            self?.asked.remove(key)
            if let host { host.projects.refresh(on: host) }
        }
    }

    /// That it was added, what is left to do for the agents that run there,
    /// and what the computer has to say of it.
    private static func news(
        _ joined: JoinedRepository, of item: ProjectWorkspace, on host: Computer
    ) -> ListMarking.Said {
        let now = host.projects.row(of: item.id.word)?.workspace ?? item
        // One asleep starts again as one awake does; one that ended has none.
        let agents = now.terminals.filter { host.terminals[$0]?.isClosing == false && host.layout.chats[$0] == nil }
            .compactMap { host.facts[$0] }.filter { $0.exitStatus == nil }.compactMap(AgentName.running)
        let next = gives(agents, at: way(to: joined.folder, from: now.folder))
        let warning = joined.warning.flatMap { $0.isEmpty ? nil : ChatWords.sentences(ReviewSource.visible($0)) }
        let added = String(localized: "\(ReviewSource.visible(joined.name)) was added.")
        let words = [added, next, warning].compactMap { $0 }.joined(separator: " ")
        return .init(words: words, undo: nil, next: next != nil)
    }

    /// How a folder is reached from another, as it is typed there: "../server".
    nonisolated static func way(to folder: String, from: String) -> String {
        let (there, here) = (folder.split(separator: "/"), from.split(separator: "/"))
        let shared = zip(there, here).prefix { $0 == $1 }.count
        return (Array(repeating: "..", count: here.count - shared) + there.dropFirst(shared).map(String.init))
            .joined(separator: "/")
    }

    /// Those that take another folder as they start. The others go where they
    /// are told.
    private static let startWithFolders: Set = ["claude", "antigravity", "codex", "pi", "gemini", "qwen"]

    /// What gives the folder at `way` to the `agents` that already run in
    /// Terminals of the work, by the names a chat knows them by: those that
    /// take one as they start are started again, the others are told where it
    /// is. None where it lies in their own; and a chat tells its agent by
    /// itself.
    static func gives(_ agents: [String], at way: String, bundle: Bundle = .main) -> String? {
        guard !agents.isEmpty, way.hasPrefix("..") else { return nil }
        let all = agents.reduce(into: [String]()) { all, agent in if !all.contains(agent) { all.append(agent) } }
        let start = all.filter { startWithFolders.contains($0) }.map(AgentName.title)
        let told = all.filter { !startWithFolders.contains($0) }.map(AgentName.title)
        let way = ReviewSource.visible(way)
        let tell: String? =
            switch told.count {
            case 0: nil
            case 1: String(localized: "Tell \(told[0]) where it is: \(way).", bundle: bundle)
            case _ where start.isEmpty: String(localized: "Tell its agents where it is: \(way).", bundle: bundle)
            default:
                String(
                    localized: "join.tell.several %@ %@",
                    defaultValue: "Tell \(RepositoryWords.listed(told, bundle: bundle)) where it is: \(way).",
                    bundle: bundle)
            }
        let again: String? =
            switch start.count {
            case 0: nil
            case 1: String(localized: "Start \(start[0]) again to give it the folder.", bundle: bundle)
            case _ where told.isEmpty:
                String(localized: "Start its agents again to give them the folder.", bundle: bundle)
            default: String(localized: "Start its other agents again to give them the folder.", bundle: bundle)
            }
        return [tell, again].compactMap { $0 }.joined(separator: " ")
    }
}

/// "Add Repository" in the menu of a piece of work: what its project has
/// besides. No row where it has them all.
struct JoinItems: View {
    let host: Computer
    let item: ProjectWorkspace
    let marking: ListMarking
    /// Beside each other, as VoiceOver's actions: they have no menus in them.
    let flat: Bool

    var body: some View {
        Offered(more: host.joins.offer(item), host: host, item: item, marking: marking, flat: flat).equatable()
    }

    /// Kept apart from what else the list is told, as a press on an open menu
    /// is lost where it is made anew meanwhile.
    private struct Offered: View, Equatable {
        let more: [ProjectRepository]
        let host: Computer
        let item: ProjectWorkspace
        let marking: ListMarking
        let flat: Bool

        nonisolated static func == (a: Self, b: Self) -> Bool {
            a.more == b.more && a.host === b.host && a.item.id == b.item.id && a.item.repos == b.item.repos
                && a.flat == b.flat
        }

        var body: some View {
            if flat {
                ForEach(more) { one in button(one, RepositoryWords.of(String(localized: "Add Repository"), one.name)) }
            } else if !more.isEmpty {
                Menu("Add Repository", systemImage: "folder.badge.plus") {
                    ForEach(more) { one in
                        button(one, (more + item.repos).short(one))
                            .accessibilityIdentifier("row-add-\(one.name)")
                    }
                }
                .accessibilityIdentifier("row-add-repository")
            }
        }

        private func button(_ one: ProjectRepository, _ words: String) -> some View {
            Button {
                host.joins.join(one, to: item, marking: marking)
            } label: {
                Text(verbatim: words)
            }
        }
    }
}
