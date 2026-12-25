import MoonshipBridge
import SwiftUI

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
        try await inTurn(on: host) { [weak self] in
            guard let self, let catalog else { return .away }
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
    }

    /// Moves the tab of an agent beside that of another one, in turn with the
    /// changes above. Which tab it is then goes by those there are by then.
    func move(_ id: TerminalID, _ landing: ListLanding, on host: Computer) async throws(ArrangeIssue) {
        try await inTurn(on: host) {
            guard let place = host.layout.place(of: id, landing) else { return nil }
            let before = host.layout.rows
            do {
                _ = try await host.request(.move(id, place))
            } catch BridgeFailure.remote(let why) {
                return .refused(why)
            } catch {
                return .unanswered
            }
            // The answer and the tabs come each their own way.
            for _ in 0..<40 where host.layout.rows == before { try? await Task.sleep(for: .milliseconds(50)) }
            return nil
        }
    }

    /// Asks for a change once the one before it is done, on the connection
    /// there was as it was asked for.
    private func inTurn(on host: Computer, _ ask: @escaping @MainActor () async -> ArrangeIssue?)
        async throws(ArrangeIssue)
    {
        let bridge = host.bridge
        let before = arranging
        let change = Task { () -> ArrangeIssue? in
            _ = await before?.value
            guard let bridge, host.bridge === bridge, host.canInteract else { return .away }
            return await ask()
        }
        arranging = change
        if let issue = await change.value { throw issue }
    }
}

/// What arranges the list of a computer: from its rows, moved with the finger
/// or from their menus. Where it was not done, the list's foot says why.
@MainActor
struct ListArranger {
    let host: Computer
    let fleet: Fleet
    let marking: ListMarking
    /// The page as the list shows it when that is asked.
    let page: () -> ListPage?

    /// Its Moonship keeps the order a person gives the list.
    var ready: Bool { host.projects.catalog?.arranges == true }
    var groups: [ProjectGroup] { host.projects.catalog?.groups ?? [] }

    /// Why a thing would not be moved now.
    func refusal(of thing: ListThing) -> ArrangeIssue? {
        guard host.canInteract else { return .away }
        if case .agent = thing { return nil }
        return ready ? nil : .older
    }

    /// Moves a thing past what stands above or below it by then.
    func move(_ thing: ListThing, up: Bool) {
        let step = {
            let steps = page()?.steps(of: thing)
            return up ? steps?.up.map(ListLanding.before) : steps?.down.map(ListLanding.after)
        }
        if case .agent = thing {
            if let landing = step() { land(thing, landing) }
        } else {
            change { step()?.words(for: thing) }
        }
    }

    /// Puts a thing where it was let go of. The list shows it there at once,
    /// and goes back where its computer does not do it. A new group of two
    /// projects is made once it has a name.
    func land(_ thing: ListThing, _ landing: ListLanding) {
        switch landing {
        case .home: break
        case .into(.project(let other)): fleet.panel = .name(.newGroup(host.id, [other, thing.word]))
        default:
            let landed = fleet.moving.land(thing, landing, on: host.id)
            Task {
                do throws(ArrangeIssue) {
                    if case .agent(let id) = thing {
                        try await host.projects.move(id, landing, on: host)
                    } else {
                        try await host.projects.arrange(on: host) { landing.words(for: thing) }
                    }
                } catch { say(error) }
                fleet.moving.settle(landed)
            }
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

    private func change(_ words: @escaping @MainActor () -> [String]?) {
        Task {
            do throws(ArrangeIssue) { try await host.projects.arrange(on: host, words) } catch { say(error) }
        }
    }

    /// Says at the list's foot why something of it was not done.
    func say(_ issue: ArrangeIssue) {
        withAnimation { marking.said = .init(words: issue.words(fleet.computerName(host)), undo: nil) }
    }
}

/// "Move Up" and "Move Down" among VoiceOver's actions of a row, where there is
/// something to move past: a finger takes the row itself.
struct StepItems: View {
    let thing: ListThing
    let page: ListPage
    let arranger: ListArranger

    var body: some View {
        if arranger.refusal(of: thing) == nil {
            let steps = page.steps(of: thing)
            if steps.up != nil {
                Button("Move Up") { arranger.move(thing, up: true) }
            }
            if steps.down != nil {
                Button("Move Down") { arranger.move(thing, up: false) }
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
        Offered(
            ready: arranger.ready, groups: arranger.groups, root: entry.root, its: entry.group?.id,
            pinned: entry.top != nil, flat: flat, arranger: arranger
        )
        .equatable()
    }

    /// Kept apart from what else the list is told, as a press on an open menu
    /// is lost where it is made anew meanwhile.
    private struct Offered: View, Equatable {
        let ready: Bool
        let groups: [ProjectGroup]
        let root: String
        /// The group it is in.
        let its: String?
        let pinned: Bool
        let flat: Bool
        let arranger: ListArranger

        nonisolated static func == (a: Self, b: Self) -> Bool {
            a.ready == b.ready && a.groups == b.groups && a.root == b.root && a.its == b.its && a.pinned == b.pinned
                && a.flat == b.flat && a.arranger.host === b.arranger.host
        }

        var body: some View {
            if !ready {
                Button("Move to Group", systemImage: Self.symbol) { arranger.say(.older) }
            } else if flat {
                ForEach(groups.filter { $0.id != its }) { group in
                    Button("Move to Group \(group.name)") { arranger.put(root, in: group.id) }
                }
                if its != nil { Button("Move Out of Its Group") { arranger.put(root, in: nil) } }
                if !pinned { new }
            } else {
                Menu("Move to Group", systemImage: Self.symbol) {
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
            Toggle(isOn: Binding(get: { its == id }, set: { _ in arranger.put(root, in: id) }), label: label)
        }

        /// The new group's name stands in its heading. What is pinned stands on
        /// top of the list without one, and nothing would tell of the group.
        private var new: some View {
            Button {
                arranger.fleet.panel = .name(.newGroup(arranger.host.id, [root]))
            } label: {
                Label("New Group…", systemImage: "plus")
                if pinned { Text("What is pinned stands above every group: unpin it first") }
            }
            .disabled(pinned)
        }
    }
}

/// The menu of a group's heading: folding it, what it is called and its
/// colour, and taking it apart.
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
            if flat { StepItems(thing: .group(group.id), page: page, arranger: arranger) }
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
