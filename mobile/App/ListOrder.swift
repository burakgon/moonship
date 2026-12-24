import MoonshipBridge
import SwiftUI

/// What a person moves in the list, by what its computer knows it by.
enum ListThing: Equatable {
    /// By its folder.
    case project(String)
    /// By their ids.
    case group(String), workspace(String)

    var word: String {
        switch self {
        case .project(let word), .group(let word), .workspace(let word): word
        }
    }
}

extension ListPage {
    /// What a thing would be moved past, one step up and one step down: a
    /// project of a group among that group's, any other and a group among
    /// what stands by itself, and a workspace among those of its project. Of
    /// what the page shows: while it shows less than all there is, nothing
    /// moves, as what lies between is not seen.
    func steps(of thing: ListThing) -> (up: String?, down: String?) {
        let mates = mates(of: thing)
        guard let at = mates.firstIndex(of: thing.word) else { return (nil, nil) }
        return (at > 0 ? mates[at - 1] : nil, at + 1 < mates.count ? mates[at + 1] : nil)
    }

    /// What stands in one row with a thing, from the top down and with the
    /// thing itself.
    private func mates(of thing: ListThing) -> [String] {
        guard whole else { return [] }
        func headings(_ stands: (ListEntry) -> Bool, groups: Bool = false) -> [String] {
            rows.compactMap { row in
                let entry = entries[row.entry]
                switch row.kind {
                case .group where groups: return entry.group?.id
                case .project where !entry.archived && stands(entry):
                    // One that is only on its way has no place yet, and the
                    // Terminals of no project never have one.
                    return project(row.entry).contains { $0.start == nil && $0.row.workspace != nil } ? entry.root : nil
                default: return nil
                }
            }
        }
        let alone = { (entry: ListEntry) in entry.top == nil && entry.group == nil }
        switch thing {
        case .group: return headings(alone, groups: true)
        case .project(let root):
            guard let of = entries.first(where: { $0.root == root }), !of.archived else { return [] }
            switch (of.top, of.group) {
            // By the order of the pinned Terminals it stands where it is.
            case (.terminal?, _): return []
            case (.pinned?, let group): return headings { $0.top == .pinned && $0.group?.id == group?.id }
            case (nil, nil): return headings(alone, groups: true)
            case (nil, let group?): return folded.contains(group.id) ? [] : headings { $0.under?.id == group.id }
            }
        case .workspace(let id):
            guard let of = entries.first(where: { $0.row.workspace?.id.word == id }), !of.archived,
                of.under.map({ folded.contains($0.id) }) != true
            else { return [] }
            return rows.compactMap { row in
                let entry = entries[row.entry]
                guard row.kind == .task, row.away == nil, entry.root == of.root, !entry.pinned, entry.start == nil else {
                    return nil
                }
                return entry.row.workspace?.id.word
            }
        }
    }
}

/// Why the list of a computer was not changed as a person asked.
enum ArrangeIssue: Error, Equatable {
    /// Its Moonship keeps no order of a person's yet.
    case older
    /// It is not connected.
    case away
    /// It refused, in its words.
    case refused(String)
    /// It did not say whether it was done.
    case unanswered

    /// What it says to a name another group has.
    static let taken = "There is a group of that name."
    /// All that it says to a name.
    private static let names = [
        taken, "A group needs a name.", "Enter a group name on one line, up to 512 bytes.",
    ]

    /// It is about the name that was written: another one may do.
    var isOfName: Bool {
        if case .refused(let words) = self { Self.names.contains(words) } else { false }
    }

    func words(_ computer: String) -> String {
        switch self {
        case .older: String(localized: "Update Moonship on \(computer) to arrange its projects.")
        case .away: String(localized: "\(computer) is not connected. Nothing was moved.")
        case .refused(let words): ChatWords.local(words)
        case .unanswered: String(localized: "\(computer) did not answer. The list shows whether it was done.")
        }
    }
}

extension Projects {
    /// Changes the order of the list or its groups on the computer that has
    /// the projects, and shows the list as it is then. `words`: the change,
    /// in those of the computer's own command, asked for once the one before
    /// it is in the list; none where there is nothing to change by then.
    func arrange(on host: Computer, _ words: @escaping @MainActor () -> [String]?) async throws(ArrangeIssue) {
        let bridge = host.bridge
        let before = arranging
        let change = Task { [weak self] () -> ArrangeIssue? in
            _ = await before?.value
            guard let self, let bridge, host.bridge === bridge, host.canInteract, let catalog else { return .away }
            guard catalog.arranges else { return .older }
            guard let words = words() else { return nil }
            do {
                try await update(on: host, animated: true) { try await $0.arrangeProjects(words) }
                return nil
            } catch BridgeFailure.remote(let why) {
                // What it was asked of may have changed meanwhile.
                refresh(on: host)
                return .refused(why)
            } catch WorkspaceIssue.busy {
                return .refused(WorkspaceIssue.busy.localizedDescription)
            } catch {
                // It may have been done: what the list is, is read, and
                // nothing is asked twice.
                refresh(on: host)
                return .unanswered
            }
        }
        arranging = change
        if let issue = await change.value { throw issue }
    }
}

/// What arranges the list of a computer, from the menus of its rows. Where
/// it was not done, the list's foot says why.
@MainActor
struct ListArranger {
    let host: Computer
    let fleet: Fleet
    let marking: ListMarking
    /// The page as it is when that is asked.
    let page: () -> ListPage?

    /// Its Moonship keeps the order a person gives the list.
    var ready: Bool { host.projects.catalog?.arranges == true }
    var groups: [ProjectGroup] { host.projects.catalog?.groups ?? [] }

    /// Moves a thing past what stands above or below it by then.
    func move(_ thing: ListThing, up: Bool) {
        change {
            let steps = page()?.steps(of: thing)
            return (up ? steps?.up : steps?.down).map { ["order", thing.word, up ? "before" : "after", $0] }
        }
    }

    /// Puts a project into a group, or into none.
    func put(_ root: String, in group: String?) {
        guard groups.first(where: { $0.projects.contains(root) })?.id != group else { return }
        change { ["groups", "put", root, group ?? "none"] }
    }

    func recolour(_ group: String, _ colour: String?) { change { ["groups", "color", group, colour ?? "none"] } }

    /// Takes a group apart: its projects stay where they stand. That is
    /// said, with the way back to its name and its colour.
    func apart(_ group: ProjectGroup) {
        Task {
            do throws(ArrangeIssue) {
                try await host.projects.arrange(on: host) { ["groups", "apart", group.id] }
                let words = String(localized: "Taken apart. Its projects stay where they are.")
                withAnimation { marking.said = .init(words: words, undo: { again(group) }) }
            } catch { say(error) }
        }
    }

    /// Makes a group again that was taken apart, of those of its projects
    /// that went into no other since.
    private func again(_ group: ProjectGroup) {
        marking.said = nil
        Task {
            do throws(ArrangeIssue) {
                try await host.projects.arrange(on: host) {
                    let left = group.projects.filter { root in !groups.contains { $0.projects.contains(root) } }
                    return left.isEmpty ? nil : ["groups", "new", group.name] + left
                }
                // It has a colour no other has until it has its own again.
                try await host.projects.arrange(on: host) {
                    groups.first { $0.name == group.name }.map { ["groups", "color", $0.id, group.colour ?? "none"] }
                }
            } catch { say(error) }
        }
    }

    /// Says that its Moonship is too old for this.
    func older() { say(.older) }

    private func change(_ words: @escaping @MainActor () -> [String]?) {
        Task {
            do throws(ArrangeIssue) { try await host.projects.arrange(on: host, words) } catch { say(error) }
        }
    }

    private func say(_ issue: ArrangeIssue) {
        withAnimation { marking.said = .init(words: issue.words(fleet.computerName(host)), undo: nil) }
    }
}

/// "Move Up" and "Move Down" in a row's menu, where there is something to
/// move past.
struct StepItems: View {
    let thing: ListThing
    let page: ListPage
    let arranger: ListArranger

    var body: some View {
        if arranger.ready {
            let steps = page.steps(of: thing)
            if steps.up != nil {
                Button("Move Up", systemImage: "arrow.up") { arranger.move(thing, up: true) }
            }
            if steps.down != nil {
                Button("Move Down", systemImage: "arrow.down") { arranger.move(thing, up: false) }
            }
        }
    }
}

/// "Move to Group" in a project's menu: the groups of its computer, the one
/// it is in ticked, none of them, and a new one.
struct GroupChoice: View {
    let entry: ListEntry
    let arranger: ListArranger
    /// Beside each other, as VoiceOver's actions: they have no menus in them.
    var flat = false

    var body: some View {
        if !arranger.ready {
            Button("Move to Group", systemImage: Self.symbol) { arranger.older() }
        } else if flat {
            ForEach(arranger.groups.filter { $0.id != entry.group?.id }) { group in
                Button("Move to Group \(group.name)") { arranger.put(entry.root, in: group.id) }
            }
            if entry.group != nil { Button("Move Out of Its Group") { arranger.put(entry.root, in: nil) } }
            if entry.top == nil { new }
        } else {
            Menu("Move to Group", systemImage: Self.symbol) {
                let groups = arranger.groups
                if !groups.isEmpty {
                    Section {
                        ForEach(groups) { group in
                            choice(group.id) {
                                Label {
                                    Text(verbatim: group.name)
                                } icon: {
                                    GroupDot.picture(group.colour)
                                }
                            }
                        }
                    }
                    Section { choice(nil) { Text("No Group") } }
                }
                Section { new }
            }
        }
    }

    private static let symbol = "rectangle.3.group"

    private func choice(_ id: String?, _ label: () -> some View) -> some View {
        Toggle(isOn: Binding(get: { entry.group?.id == id }, set: { _ in arranger.put(entry.root, in: id) }), label: label)
    }

    /// The new group's name stands in its heading. What is pinned stands on
    /// top of the list without one, and nothing would tell of the group.
    private var new: some View {
        Button {
            arranger.fleet.panel = .name(.newGroup(arranger.host.id, entry.root))
        } label: {
            Label("New Group…", systemImage: "plus")
            if entry.top != nil { Text("What is pinned stands above every group: unpin it first") }
        }
        .disabled(entry.top != nil)
    }
}

/// The menu of a group's heading: folding it, where it stands, what it is
/// called and its colour, and taking it apart.
struct GroupItems: View {
    let group: ProjectGroup
    let page: ListPage
    let arranger: ListArranger
    /// Beside each other, as VoiceOver's actions: they have no menus in them.
    var flat = false
    let fold: () -> Void

    var body: some View {
        let folded = page.folded.contains(group.id)
        Section {
            Button(
                folded ? String(localized: "Show Group") : String(localized: "Fold Group"),
                systemImage: folded ? "chevron.right" : "chevron.down", action: fold)
        }
        if arranger.host.online {
            Section { StepItems(thing: .group(group.id), page: page, arranger: arranger) }
            Section {
                Button("Rename Group…", systemImage: "pencil") {
                    arranger.fleet.panel = .name(.group(arranger.host.id, group.id))
                }
                if !flat {
                    Menu("Colour", systemImage: "paintpalette") { colours }
                }
            }
            Section {
                Button("Take Group Apart", systemImage: "rectangle.dashed") { arranger.apart(group) }
            }
            if flat { colours }
        }
    }

    @ViewBuilder private var colours: some View {
        Section {
            ForEach(AgentProfile.colours, id: \.self) { colour in choice(colour, GroupDot.name(colour)) }
        }
        Section { choice(nil, String(localized: "None")) }
    }

    @ViewBuilder private func choice(_ colour: String?, _ name: String) -> some View {
        if flat {
            if colour != group.colour {
                Button("Colour: \(name)") { arranger.recolour(group.id, colour) }
            }
        } else {
            Toggle(isOn: Binding(get: { group.colour == colour }, set: { _ in arranger.recolour(group.id, colour) })) {
                Label {
                    Text(verbatim: name)
                } icon: {
                    GroupDot.picture(colour)
                }
            }
        }
    }
}

/// A group's colour, as the dot before its name: one of those a project
/// has, or grey.
struct GroupDot: View {
    let colour: String?
    let size: CGFloat

    var body: some View {
        Circle().fill(Self.ink(colour)).frame(width: size, height: size).accessibilityHidden(true)
    }

    static func ink(_ colour: String?) -> Color {
        colour.flatMap(ProjectHue.index).map(ProjectHue.dot) ?? Color(.systemGray)
    }

    /// The dot in a menu, which draws no view of its own.
    static func picture(_ colour: String?) -> Image {
        let dot = UIImage(systemName: "circle.fill") ?? UIImage()
        return Image(uiImage: dot.withTintColor(UIColor(ink(colour)), renderingMode: .alwaysOriginal))
    }

    static func name(_ colour: String) -> String {
        switch colour {
        case "blue": String(localized: "Blue")
        case "orange": String(localized: "Orange")
        case "purple": String(localized: "Purple")
        case "teal": String(localized: "Teal")
        case "red": String(localized: "Red")
        case "green": String(localized: "Green")
        case "pink": String(localized: "Pink")
        default: String(localized: "Yellow")
        }
    }
}
