import MoonshipBridge
import SwiftUI

/// The projects of every computer that runs Moonship. A row starts new work
/// in its project; its name and its place in the list change by its swipe.
struct ProjectsPage: View {
    @Environment(Fleet.self) private var fleet
    @State private var renaming: Named?
    @State private var name = ""

    /// A project whose name is being written.
    private struct Named {
        let host: Computer
        let root: String
        let name: String
    }

    /// What a computer has to show here.
    private enum Stand: Equatable {
        case some, none, asking, away, older
        case failed(String)
    }

    private var hosts: [Computer] { fleet.moonships }
    private var lone: Computer? { hosts.count == 1 ? hosts.first : nil }
    /// Where a folder can be opened as a project.
    private var able: [Computer] { hosts.filter { $0.canInteract && $0.projects.catalog != nil } }

    private func stand(_ host: Computer) -> Stand {
        if host.projects.told.contains(where: { $0.primary != nil }) { return .some }
        if host.projects.catalog != nil { return .none }
        guard host.online else { return .away }
        if host.projects.older { return .older }
        return host.projects.failure.map { .failed($0) } ?? .asking
    }

    var body: some View {
        @Bindable var place = fleet.morePlace
        let stands = hosts.map { ($0, stand($0)) }
        // Where nothing is to be listed, one sentence stands for them all.
        let bare = !stands.contains { $0.1 == .some }
        List {
            ForEach(stands, id: \.0.id) { host, stand in
                Section {
                    section(host, stand, bare: bare)
                } header: {
                    if lone == nil, stand != .away, !(bare && stand == .none) {
                        SectionTitle(Text(verbatim: fleet.computerName(host)))
                    }
                }
            }
        }
        .listStyle(.plain)
        .environment(\.defaultMinListRowHeight, 30)
        .accessibilityIdentifier("projects-page")
        .overlay { if bare { emptiness(stands.map(\.1)) } }
        .pageFoot { PlaceFoot(lone: lone, said: $place.said) }
        .navigationTitle("Projects").navigationBarTitleDisplayMode(.inline)
        .navigationSubtitle(PlaceFoot.subtitle(lone) ?? Text(verbatim: ""))
        .toolbar { ToolbarItem(placement: .topBarTrailing) { adds } }
        .refreshable { for host in able { host.projects.refresh(on: host) } }
        .nameAlert(
            Text("Rename Project"), item: $renaming, text: $name,
            prompt: Text(verbatim: renaming.map { ($0.root as NSString).lastPathComponent } ?? ""),
            confirm: Text("Rename"), confirmID: "project-rename"
        ) { asked, name in
            let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
            if name != asked.name { change(["settings", asked.root, "name", name], on: asked.host) }
        }
    }

    /// A folder of a computer becomes a project: where several can take one,
    /// it is asked first of which.
    @ViewBuilder private var adds: some View {
        if able.count > 1 {
            Menu("Open Folder…", systemImage: "plus") {
                ForEach(able) { host in
                    Button {
                        fleet.panel = .addProject(host.id)
                    } label: {
                        Text(verbatim: fleet.computerName(host))
                    }
                }
            }
            .accessibilityIdentifier("project-add")
        } else {
            Button("Open Folder…", systemImage: "plus") {
                if let host = able.first { fleet.panel = .addProject(host.id) }
            }
            .disabled(able.isEmpty)
            .accessibilityIdentifier("project-add")
        }
    }

    @ViewBuilder private func section(_ host: Computer, _ stand: Stand, bare: Bool) -> some View {
        switch stand {
        case .some:
            // What it had is still read here, though nothing changes there now.
            if !host.online, lone == nil { AwayLine(host: host).planeRow() }
            ForEach(host.projects.told) { group in
                if let primary = group.primary {
                    ProjectLine(host: host, group: group, primary: primary) {
                        name = $0
                        renaming = Named(host: host, root: primary.root, name: $0)
                    } change: {
                        change($0, on: host)
                    }
                }
            }
        case .away: if lone == nil { AwayLine(host: host).planeRow() }
        case .none: if !bare { sentence(Text("No projects"), Ink.secondary) }
        case .asking: if !bare { sentence(Text("Reading…"), Ink.secondary) }
        case .older:
            if lone == nil || !bare { sentence(Text("Update Moonship there to see its projects here."), Ink.secondary) }
        case .failed(let why):
            NetLine(
                .failed, text: Text(verbatim: why), actionTitle: Text("Try Again"), actionID: "projects-again"
            ) {
                host.projects.retry(on: host)
            }
            .planeRow()
        }
    }

    private func sentence(_ words: Text, _ ink: Color) -> some View {
        words.font(.subheadline).foregroundStyle(ink).planeRow()
    }

    /// Has the computer change a project, and says at the foot why it did not.
    private func change(_ words: [String], on host: Computer) {
        let place = fleet.morePlace
        Task {
            let answer = await host.projectAnswer(words)
            host.projects.refresh(on: host)
            if case .failure(let why) = answer { place.say(ProjectWords.refusal(why.words)) }
        }
    }

    @ViewBuilder private func emptiness(_ stands: [Stand]) -> some View {
        if stands.isEmpty {
            ContentUnavailableView(
                "No projects", systemImage: MoreRow.projects.symbol,
                description: Text("These come from computers that run Moonship.").foregroundStyle(Ink.secondary))
        } else if stands.contains(.none) {
            ContentUnavailableView(
                "No projects", systemImage: MoreRow.projects.symbol,
                description: Text("Open a folder of the computer to work in it.").foregroundStyle(Ink.secondary))
        } else if stands.contains(.asking) {
            ProgressView()
        } else if let lone {
            if stands == [.older] {
                ContentUnavailableView(
                    "No projects", systemImage: MoreRow.projects.symbol,
                    description: Text("Update Moonship there to see its projects here.").foregroundStyle(Ink.secondary))
            } else if stands == [.away], lone.state != .dialing {
                // The way to reach it is at the foot.
                ContentUnavailableView("\(fleet.computerName(lone)) is offline", systemImage: "wifi.slash")
            }
        }
    }
}

/// A project's row: its letters, its name, and what its folder is.
private struct ProjectLine: View {
    let host: Computer
    let group: Projects.Group
    let primary: ProjectWorkspace
    let rename: (String) -> Void
    let change: ([String]) -> Void
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1
    @State private var removing = false

    private var name: String { ReviewSource.visible(host.projects.projectName(group)) }
    private var kind: String {
        guard primary.isGit else { return String(localized: "Folder") }
        return primary.branch.isEmpty ? "Git" : "Git · " + ReviewSource.visible(primary.branch)
    }

    var body: some View {
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6)) : AnyLayout(HStackLayout(spacing: 12))
        Button {
            fleet.panel = .newWorkspace(host.id, primary)
        } label: {
            layout {
                if let tile = host.projects.tile(root: primary.root) {
                    ProjectBadge(letters: tile.letters, hue: tile.hue, dark: theme.isDark, size: 28 * min(scale, 1.5))
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: name).font(.body.weight(.medium)).lineLimit(2)
                    Text(verbatim: kind).font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(1)
                        .truncationMode(.middle)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint("Starts new work in it")
        .accessibilityIdentifier("project-" + name)
        .listRowInsets(EdgeInsets(top: 9, leading: Measure.margin, bottom: 9, trailing: Measure.margin))
        .listRowSeparator(.hidden)
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            // An older computer does neither from here.
            if host.doesWork {
                // Its row stays until the question under it is answered.
                Button("Remove…", systemImage: "minus.circle", action: remove).tint(Ink.failed)
                    .accessibilityIdentifier("project-remove")
                Button("Rename…", systemImage: "pencil") { rename(group.name) }.tint(Color(white: 0.42))
                    .accessibilityIdentifier("project-name")
            }
        }
        .askBeside(
            Text("Remove “\(name)” from Moonship?"), isPresented: $removing,
            message: Text(
                "Moonship forgets this project, its rows in the list and its settings here. It does not delete the folder or its workspaces."
            )
        ) {
            Button("Remove", role: .destructive) { change(["remove", primary.root]) }
                .accessibilityIdentifier("project-remove-now")
        }
    }

    /// The computer keeps a project while something is open in it: said at
    /// once, rather than after the question.
    private func remove() {
        let open = group.workspaces.reduce(0) { $0 + ($1.workspace?.terminals.count ?? 0) }
        if open == 0 { removing = true } else { fleet.morePlace.say(ProjectWords.busy(open)) }
    }
}

/// What a computer says of a project it did not change, in this phone's words.
enum ProjectWords {
    static func busy(_ open: Int) -> String {
        open == 1
            ? String(localized: "Close the project’s Terminal first: 1 is open.")
            : String(localized: "Close the project’s Terminals first: \(open) are open.")
    }

    static func refusal(_ words: String) -> String {
        if words.hasPrefix("Close the project’s Terminal"),
            let open = words.split(separator: " ").lazy.compactMap({ Int($0) }).first
        {
            return busy(open)
        }
        if words == "A project’s name is one line, up to 512 bytes." {
            return String(localized: "A project’s name is one line, up to 512 bytes.")
        }
        return ChatWords.sentences(words)
    }
}
