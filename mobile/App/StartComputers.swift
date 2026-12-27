import MoonshipBridge
import SwiftUI

/// What choosing a computer means for what a start's page stands on.
struct StartComputerRow: Identifiable, Equatable {
    enum Leads: Equatable {
        /// The page stands on that already.
        case stays
        /// To the project or the folder that is there.
        case there(String)
        case clone, lost
        /// A new project, or work in none, goes to that one.
        case computer
    }

    let computer: UUID
    let name: String
    /// What it means, said under the name.
    var says: String?
    var chosen = false
    var off = false
    let leads: Leads

    var id: String {
        if case .there(let path) = leads { return computer.uuidString + path }
        return computer.uuidString
    }
}

extension StartNow {
    /// The repository of what the page stands on, with the branch or the pull
    /// request that led there.
    var repository: RepositoryPlace? {
        switch goals.other {
        case .clone(let clone)?: return clone.place
        case .coming(let coming)?: return coming.clone.place
        case .folder(let folder)?: return folder.repository
        case .lost?: return nil
        case nil: break
        }
        guard var place = source?.repository else { return nil }
        (place.branch, place.pull) = (goals.want?.branch, goals.want?.pull)
        return place
    }

    /// That project where it is now, for another computer to be told of.
    var origin: StartSource? {
        guard let computer else { return nil }
        switch goals.other {
        case .clone(let clone)?: return clone.from
        case .coming(let coming)?: return coming.clone.from
        case .lost(let source)?: return source
        case .folder(let folder)?:
            return StartSource(computer: computer.id, root: folder.path, name: folder.name, git: folder.git != false)
        case nil:
            return source.map {
                StartSource(
                    computer: computer.id, root: $0.root, name: computer.projects.projectName(for: $0),
                    git: $0.holdsGit)
            }
        }
    }

    /// The computers, each with what choosing it means.
    var computers: [StartComputerRow] {
        let away = String(localized: "Not connected")
        guard goals.kind == .project else {
            return fleet.startComputers.map { host in
                let usual = goals.kind == .new ? facts.places[host.id].map { $0.short($0.usual) } : nil
                return StartComputerRow(
                    computer: host.id, name: fleet.computerName(host), says: host.online ? usual : away,
                    chosen: host.id == computer?.id, off: !host.online, leads: .computer)
            }
        }
        return fleet.startFinds(for: computer?.id).machines.flatMap { machine -> [StartComputerRow] in
            let mine = machine.id == computer?.id
            func row(_ says: String, _ leads: StartComputerRow.Leads) -> StartComputerRow {
                StartComputerRow(
                    computer: machine.id, name: machine.name, says: says, chosen: leads == .stays,
                    off: !machine.reached, leads: leads)
            }
            if mine {
                let here: String =
                    switch goals.other {
                    case _ where !machine.reached: away
                    case .clone?: String(localized: "Will be cloned there")
                    case .lost?: String(localized: "Not found there")
                    default: path ?? ""
                    }
                guard case .clone(let clone)? = goals.other else { return [row(here, .stays)] }
                return [row(here, .stays)] + there(StartFinds.standings(of: clone.place, on: machine), on: machine)
            }
            if case .lost(let source)? = goals.other, source.computer == machine.id, machine.reached {
                return [row(machine.places?.short(source.root) ?? source.root, .there(source.root))]
            }
            let standings = StartFinds.standings(of: repository, on: machine)
            let there = there(standings, on: machine)
            if !there.isEmpty { return there }
            let says = standings.first.map { StartWords.standing($0, short: { $0 }) } ?? away
            return [row(says, standings.first == .cloned ? .clone : .lost)]
        }
    }

    private func there(_ standings: [StartFinds.Standing], on machine: StartFinds.Machine) -> [StartComputerRow] {
        standings.compactMap { standing in
            let path: String
            switch standing {
            case .project(let root, _): path = root
            case .folder(let folder, _): path = folder.folder
            case .cloned, .missing, .off: return nil
            }
            let says = StartWords.standing(standing) { machine.places?.short($0) ?? FolderPath.short($0) }
            return StartComputerRow(computer: machine.id, name: machine.name, says: says, leads: .there(path))
        }
    }

    /// The folder that what the page stands on is in, as a person reads it.
    var path: String? {
        // What is gone with its computer is in no folder of this one.
        if case .computer? = vanished { return nil }
        return switch (goals.kind, goals.other) {
        case (.new, _) where turning?.neither == true: nil
        case (.new, _):
            turnOwn.map { short($0.folder) } ?? newFolder.map { short($0.parent) + "/" + ($0.leaf ?? "…") }
        case (.none, _): goals.loose.folder.map(short) ?? places?.home
        case (.project, .folder(let folder)?): short(folder.path)
        case (.project, .clone(let clone)?):
            cloneFolder(of: clone).map { short(FolderPath.join($0.parent, $0.leaf)) }
        case (.project, .coming(let coming)?): short(coming.folder)
        case (.project, .lost(let lost)?):
            places.map { short(FolderPath.join($0.usual, FolderPath.name(lost.root))) }
        case (.project, nil): source.map { short($0.root) }
        }
    }
}

extension Fleet {
    /// Another computer is chosen: what is written goes along, to what that
    /// one has of the project, or to what it would get.
    func choose(_ row: StartComputerRow) {
        guard !row.off, let host = computers.first(where: { $0.id == row.computer }) else { return }
        let now = StartNow(self)
        switch row.leads {
        case .stays: break
        case .computer: startDraft.choose(computer: host.id)
        case .there(let path): stand(on: path, on: host)
        case .clone:
            guard let place = now.repository else { return }
            var clone = StartClone(place: place, from: now.origin)
            if case .clone(let own)? = now.goals.other { clone.typed = own.typed }
            startDraft.choose(.clone(clone), on: host.id)
        case .lost:
            guard let origin = now.origin else { return }
            startDraft.choose(.lost(origin), on: host.id)
        }
        startDraft.acted()
    }
}

/// The menu of the computers.
struct StartComputers: View {
    let now: StartNow
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Section {
            ForEach(now.computers) { row in
                Toggle(isOn: Binding(get: { row.chosen }, set: { _ in fleet.choose(row) })) {
                    Text(verbatim: row.name)
                    if let says = row.says { Text(verbatim: says) }
                }
                .disabled(row.off && !row.chosen)
            }
        }
        Section { Menu("Add a Computer…", systemImage: "plus") { AddWays() } }
    }
}
