import MoonshipBridge
import UIKit

// Where a start goes, for each of the three ways to begin: what the page
// shows of it, what its one sentence and its button say, and what the
// computer is asked.

extension Computer {
    /// When a person last wrote in a project here, for the order of a list;
    /// on a computer that does not tell it when they last looked at it.
    func wrote(in root: String) -> Double {
        guard let list = layout.list else { return 0 }
        if let told = list.wrote { return Double(told.projects[root]?.wrote ?? 0) }
        guard let group = projects.group(of: root) else { return 0 }
        let rows = group.workspaces.flatMap { row in
            (row.workspace.map { [MarkedRow.workspace($0.id.word)] } ?? []) + row.terminals.map(MarkedRow.terminal)
        }
        return Double(rows.compactMap { list.touched[$0] }.max() ?? 0)
    }

    /// When they last wrote anywhere on it, also in no project.
    var lastWrote: Double {
        if let told = layout.list?.wrote {
            return Double((told.projects.values.map(\.wrote) + told.rows.values.map(\.wrote)).max() ?? 0)
        }
        return projects.told.map { wrote(in: $0.primary?.root ?? "") }.max() ?? 0
    }

    /// The projects as the page's list has them, also while it is away.
    var startProjects: [StartFinds.Project] {
        let own = projects.told.compactMap { group -> StartFinds.Project? in
            guard let item = group.primary else { return nil }
            return StartFinds.Project(
                projects.projectName(group), root: item.root, wrote: wrote(in: item.root), repository: item.repository,
                upstreams: item.upstreams, git: item.holdsGit, archived: item.isArchived)
        }
        let coming = (projects.catalog?.coming ?? []).map {
            StartFinds.Project(
                $0.title, root: $0.folder, wrote: $0.since, repository: $0.repository, coming: $0.state != .failed)
        }
        return own + coming
    }
}

extension Fleet {
    /// The computers that work can begin on.
    var startComputers: [Computer] { computers.filter { $0.profile.mode == .moonship } }

    /// All that can be chosen on the page, for the computer it stands on.
    func startFinds(for page: UUID?, words: String = "") -> StartFinds {
        let facts = startDraft.facts
        let machines = startComputers.map {
            StartFinds.Machine(
                computerName($0), id: $0.id, reached: $0.online, projects: $0.startProjects, places: facts.places[$0.id]
            )
        }
        // One's own as the computer reads them that would clone, else as any
        // that is signed in.
        let order = startComputers.sorted { $0.id == page && $1.id != page }
        let own = order.lazy.compactMap { facts.own[$0.id]?.items }.first ?? []
        let found =
            words.isEmpty ? [] : order.lazy.compactMap { facts.found[.init(computer: $0.id, what: words)]?.items }.first
        return StartFinds(machines, page: page, own: own, found: found ?? [])
    }

    /// The computer that a new project and work in none begin on, where none
    /// was chosen: a phone is no computer itself, so the one last written on.
    var lastWritten: Computer? {
        let able = startComputers
        let near = able.filter { $0.online || $0.state == .dialing || $0.state == .suspended }
        let newest = near.max { $0.lastWrote < $1.lastWrote }
        return newest.flatMap { $0.lastWrote > 0 ? $0 : nil } ?? near.first { $0 === current } ?? near.first
            ?? able.first
    }
}

extension StartNow {
    var facts: StartFacts { fleet.startDraft.facts }
    var places: ComputerPlaces? { computer.flatMap { facts.places[$0.id] } }
    /// Its Moonship makes, clones and adds before it starts.
    var begins: Bool { computer?.projects.catalog?.begins == true }
    var kind: StartScene.Kind { goals.kind }

    /// A path there as a person reads it.
    func short(_ path: String) -> String { computer.map { fleet.short(path, on: $0) } ?? path }

    private func asked(_ what: String, _ folder: String = "") -> StartFacts.Asked? {
        computer.map { .init(computer: $0.id, what: what, folder: folder) }
    }

    /// The folder a new project gets: where a person put it, else the usual
    /// place, and what its name is spelled as.
    var newFolder: (parent: String, leaf: String?)? {
        (goals.new.parent ?? places?.usual).map { ($0, goals.new.folder) }
    }
    /// The whole of it, once there is a name.
    var newPath: String? { newFolder.flatMap { at in at.leaf.map { FolderPath.join(at.parent, $0) } } }

    /// What a look at the repository's address said.
    func look(of clone: StartClone) -> AddressLook? {
        asked(clone.address, clonePath(of: clone, asked: true) ?? "").flatMap { facts.looks[$0] }
    }

    /// Where the repository goes. `asked`: only where a person said it, as
    /// the computer is asked about it.
    func clonePath(of clone: StartClone, asked: Bool = false) -> String? {
        if asked { return clone.named ? cloneFolder(of: clone).map { FolderPath.join($0.parent, $0.leaf) } : nil }
        return cloneFolder(of: clone).map { FolderPath.join($0.parent, $0.leaf) }
    }

    func cloneFolder(of clone: StartClone) -> (parent: String, leaf: String)? {
        if !clone.named, let told = facts.looks[.init(computer: computer?.id ?? UUID(), what: clone.address)]?.folder {
            return (FolderPath.above(told), FolderPath.name(told))
        }
        guard let usual = places?.usual else { return nil }
        let leaf = clone.leaf ?? clone.place.name
        // Another one of the name stands there: into a folder of its owner.
        let by = clone.parent == nil && other(than: clone.place, at: FolderPath.join(usual, leaf))
        return (clone.parent ?? (by ? FolderPath.join(usual, clone.place.owner) : usual), leaf)
    }

    /// Something that is not that repository is in this folder.
    private func other(than place: RepositoryPlace, at path: String) -> Bool {
        guard let computer else { return false }
        let known =
            computer.startProjects.map { ($0.root, $0.repository) }
            + (places?.folders ?? []).map { ($0.folder, $0.repository) }
        guard let there = known.first(where: { $0.0.lowercased() == path.lowercased() }) else { return false }
        return there.1.map { !RepositoryPlace.same($0.origin, place.origin) } ?? true
    }

    // MARK: What it says

    /// What of the page decides its sentence and its button.
    var scene: StartScene {
        var scene = StartScene(goal)
        scene.turn = turn
        scene.line =
            switch computer?.state {
            case .online?: .there
            case .dialing?, .suspended?: .connecting
            default: .off
            }
        scene.begins = begins || !known
        scene.words = !draft.empty
        scene.shell = agent.isEmpty
        scene.terminal = !agent.isEmpty && !chat
        scene.lacks = lacks
        scene.installs = places?.gitInstall.isEmpty != true
        return scene
    }

    /// The agent that was chosen for the words is not on this computer.
    var lacks: Bool {
        guard known, let computer, let chosen = draft.agent, !chosen.isEmpty else { return false }
        return !(computer.agentProfiles?.map(\.id) ?? computer.installedAgents).contains(chosen)
    }

    var goal: StartScene.Goal {
        switch goals.kind {
        case .new: return .new(newScene)
        case .none: return .loose(project: looseProject.map { computer?.projects.projectName(for: $0) ?? $0.project })
        case .project: break
        }
        switch goals.other {
        case .folder?: return .folder
        case .clone(let clone)?: return .clone(cloneScene(clone))
        case .lost(let source)?:
            let host = fleet.computers.first { $0.id == source.computer }
            // Only a project of that computer's list can be published from here.
            let listed = host?.projects.group(of: source.root) != nil
            return .lost(
                .init(
                    source.name, git: source.git && listed, from: host.map(fleet.computerName) ?? "",
                    reached: host?.online == true))
        case .coming(let coming)?: return .project(coming.title, standing(of: coming))
        case nil: break
        }
        guard let source, let computer else {
            let finds = fleet.startFinds(for: computer?.id)
            return .nothing(found: !known || finds.hasProjects || finds.worked() != nil)
        }
        let name = computer.projects.projectName(for: source)
        if source.isGone { return .project(name, .gone) }
        let note = draft.note.flatMap { $0.root.utf8.elementsEqual(source.root.utf8) ? $0.says : nil }
        return .project(name, .there(note))
    }

    /// The project of the list that a folder chosen for work in none is of.
    var looseProject: ProjectWorkspace? {
        guard let folder = goals.loose.folder else { return nil }
        return computer?.projects.groups.first { $0.id == Data(folder.utf8) }?.primary
    }

    private func standing(of coming: StartComing) -> StartScene.Standing {
        let entry = computer?.projects.catalog?.coming.first { $0.id.word == coming.id }
        let told = asked(coming.id).flatMap { facts.clones[$0] }
        let stopping = facts.stopping.contains(coming.id) || (told?.state ?? entry?.state) == .stopping
        return .coming(
            percent: told?.percent, waits: told?.waits.nilIfEmpty, stopping: stopping, starts: entry?.terminal != nil)
    }

    private var newScene: StartScene.New {
        var new = StartScene.New(goals.new.name)
        new.git = places?.git ?? true
        guard let at = newFolder, let path = newPath, let computer else { return new }
        // What the list tells is known at once, the rest once it was asked.
        let listed = computer.startProjects.contains { $0.root.lowercased() == path.lowercased() }
        let check = asked(path).flatMap { facts.checks[$0] }
        new.taken =
            listed || check?.taken != nil
            || places?.folders.contains { $0.folder.lowercased() == path.lowercased() } == true
        new.switches = check?.taken != .file
        new.makes = check?.makes.max { $0.utf8.count < $1.utf8.count }.map(short)
        new.inside = check?.inside
        new.unwritable = check?.writes == false ? short(at.parent) : nil
        if let twin = newTwin {
            new.elsewhere = twin.machine.name
            new.published = twin.place != nil
        }
        return new
    }

    /// Something is where the new project would go.
    var newIsTaken: Bool { newScene.taken }

    /// Another computer has one of that name, whoever's it is.
    var newTwin: (machine: StartFinds.Machine, root: String, place: RepositoryPlace?, listed: Bool)? {
        // A conversation does not leave its computer.
        guard turning == nil, let leaf = goals.new.folder?.lowercased() else { return nil }
        for machine in fleet.startFinds(for: computer?.id).machines where machine.id != computer?.id && machine.reached
        {
            if let one = machine.projects.first(where: {
                !$0.coming && (FolderPath.name($0.root).lowercased() == leaf || $0.name.lowercased() == leaf)
            }) {
                return (machine, one.root, one.repository, true)
            }
            if let one = machine.folders.first(where: { $0.name.lowercased() == leaf }) {
                return (machine, one.folder, one.repository, false)
            }
        }
        return nil
    }

    private func cloneScene(_ clone: StartClone) -> StartScene.Clone {
        var says = StartScene.Clone(clone.place.shown)
        let there = cloneThere(clone) != nil
        // One that is there already is not cloned, whatever its server says.
        let look = there ? nil : look(of: clone)
        says.failed = clone.failed
        says.told = (clone.failed == nil ? look?.why : clone.detail)?.nilIfEmpty != nil
        says.refused = look?.refuses == true ? look?.signIn == "github" ? .gitHub : StartScene.Clone.Help.none : nil
        says.noGit = look?.state == .nogit || places?.git == false
        says.has = there
        says.named = clone.named
        if clone.named, let path = clonePath(of: clone) {
            says.taken = asked(path).flatMap { facts.checks[$0] }.map { $0.taken != nil && !$0.empty } == true
        }
        says.empty = look?.state == .empty
        if clone.place.branch != nil || clone.place.pull != nil, let look, look.lacks { says.lacks = look.why }
        if let from = clone.from {
            let host = fleet.computers.first { $0.id == from.computer }
            says.from = host.map(fleet.computerName) ?? ""
            says.fromReached = host?.online == true
            says.stays = facts.left[.init(computer: from.computer, what: from.root)] ?? StaysBehind()
        }
        return says
    }

    /// The branch or the pull request its address leads to, as the computer found it: a link
    /// into a folder of a branch has that folder behind the branch's name. Neither once it found
    /// that there is none; and before it has answered, what the address says.
    func want(of clone: StartClone) -> (branch: String?, pull: Int?) {
        let (place, look) = (clone.place, look(of: clone))
        if look?.lacks == true { return (nil, nil) }
        return (place.branch == nil || place.pull != nil ? place.branch : look?.branch ?? place.branch, place.pull)
    }

    /// Its repository, with that branch or pull request.
    func about(_ clone: StartClone) -> RepositoryPlace {
        var place = clone.place
        (place.branch, place.pull) = want(of: clone)
        return place
    }

    /// That very repository on this computer, as a project or as a folder.
    func cloneThere(_ clone: StartClone) -> StartFinds.Standing? {
        guard let machine = fleet.startFinds(for: computer?.id).machines.first(where: { $0.id == computer?.id }) else {
            return nil
        }
        return StartFinds.standings(of: clone.place, on: machine).first {
            switch $0 {
            case .project(_, of: nil), .folder(_, of: nil): true
            default: false
            }
        }
    }

    // MARK: What the computer is asked

    /// The branch or the pull request a project of the list starts from that
    /// its branches do not have: the computer fetches it first.
    var fetches: StartWant? {
        guard kind == .project, goals.other == nil, let want = goals.want, place != .folder, place != .row else {
            return nil
        }
        if want.pull != nil { return want }
        guard case .from(want.branch) = place else { return nil }
        return want.branch.flatMap { branches?.bases.named($0) } == nil ? want : nil
    }

    /// What stands for the project until the list has it.
    var awaited: ProjectWorkspace? {
        let path: String? =
            switch (goals.kind, goals.other) {
            case (.new, _): newPath
            // An older computer has not told where its home folder is.
            case (.none, _): goals.loose.folder ?? places?.home ?? (known && !begins ? "/" : nil)
            case (.project, .folder(let folder)?): folder.path
            case (.project, .clone(let clone)?): clonePath(of: clone)
            case (.project, .coming(let coming)?): coming.folder
            case (.project, _): nil
            }
        return path.flatMap { ProjectWorkspace(awaiting: $0, named: goals.kind == .new ? goals.new.trimmed : nil) }
    }

    /// Where work goes in what the list does not have yet: into its folder, or
    /// on a new branch where there can be one.
    var awaitedPlace: StartPlace {
        let branches =
            switch (goals.kind, goals.other) {
            case (.project, .clone(let clone)?): look(of: clone)?.state != .empty
            case (.project, .coming(let coming)?): look(of: coming.clone)?.state != .empty
            case (.project, .folder(let folder)?): folder.git != false
            default: false
            }
        guard branches else { return .folder }
        let chosen = draft.place ?? (last.place == .main ? .main : .folder)
        return chosen == .folder ? .folder : .main
    }

    /// The order for a start that makes, clones or adds its folder first, of
    /// what `start` has of its agent; nil for one that needs none of it.
    func begin(_ start: StartOrder) -> BeginOrder? {
        var order: BeginOrder
        switch (goals.kind, goals.other) {
        case (.none, _): return nil
        case (.new, _):
            guard let path = newPath else { return nil }
            order = BeginOrder(kind: .new, folder: path)
            if goals.new.trimmed != FolderPath.name(path) { order.title = goals.new.trimmed }
        case (.project, .folder(let folder)?): order = BeginOrder(kind: .add, folder: folder.path)
        case (.project, .clone(let clone)?):
            guard let path = clonePath(of: clone) else { return nil }
            order = self.order(clone, at: path)
        case (.project, .coming(let coming)?): order = self.order(coming.clone, at: coming.folder)
        case (.project, .lost?): return nil
        case (.project, nil):
            guard let want = fetches, let source, let place = source.repository else { return nil }
            order = BeginOrder(kind: .clone, folder: source.root)
            (order.address, order.branch, order.pull) = (place.address, want.branch, want.pull)
        }
        order.place = kind == .new ? nil : place == .folder ? "folder" : "branch"
        guard kind == .project && goals.other == nil || scene.verb.starts || !draft.empty else { return order }
        let words = draft.words.trimmingCharacters(in: .whitespacesAndNewlines)
        var first = BeginOrder.Start(agent: start.program, words: start.asks ? words : "")
        if !start.asks { first.name = words.nilIfEmpty }
        let choice = start.choice
        if let at = choice.firstIndex(of: "--model"), at + 1 < choice.count {
            if choice[at + 1].isEmpty { first.standard = true } else { first.model = choice[at + 1] }
        }
        if let at = choice.firstIndex(of: "--effort"), at + 1 < choice.count { first.effort = choice[at + 1] }
        if !draft.files.isEmpty {
            let from = UIDevice.current.model
            first.awaits = StartFileNames.distinct(draft.files.map(\.name)).map { .init(name: $0, from: from) }
        }
        order.start = first
        return order
    }

    private func order(_ clone: StartClone, at path: String) -> BeginOrder {
        var order = BeginOrder(kind: .clone, folder: path)
        order.address = clone.address
        (order.branch, order.pull) = want(of: clone)
        if let from = clone.from {
            let name = fleet.computers.first { $0.id == from.computer }.map(fleet.computerName) ?? ""
            let left = facts.left[.init(computer: from.computer, what: from.root)]
            order.from = .init(computer: name, root: from.root, files: left?.files ?? [])
        }
        return order
    }
}

/// The names of files that go with a start's words: they lie beside each
/// other there, and each is told by its name.
enum StartFileNames {
    static func distinct(_ names: [String]) -> [String] {
        var used = Set<String>()
        return names.map { name in
            var (one, number) = (name, 2)
            while !used.insert(one.lowercased()).inserted {
                let dot = name.lastIndex(of: ".").flatMap { $0 == name.startIndex ? nil : $0 } ?? name.endIndex
                one = "\(name[..<dot]) \(number)\(name[dot...])"
                number += 1
            }
            return one
        }
    }
}
