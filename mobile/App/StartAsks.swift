import MoonshipBridge
import SwiftUI

extension StartNow {
    /// The repository to be looked at, as it would be cloned there. Of one that
    /// is there already nothing is asked but which branch a link into one is
    /// about, where its folders may stand behind the name.
    var looksAt: (address: String, folder: String?)? {
        guard case .clone(let clone)? = goals.other, kind == .project,
            cloneThere(clone) == nil || clone.place.pull == nil && clone.place.branch?.contains("/") == true
        else { return nil }
        return (clone.address, clonePath(of: clone, asked: true))
    }

    /// The folder where something may stand already.
    var checks: String? {
        switch (kind, goals.other) {
        case (.new, _): newPath
        case (.project, .clone(let clone)?): clonePath(of: clone, asked: true)
        default: nil
        }
    }

    /// The project that is cloned from here to another computer, which may
    /// have more than was pushed.
    var leaves: (source: StartSource, computer: Computer)? {
        guard case .clone(let clone)? = goals.other, kind == .project, let from = clone.from,
            let host = fleet.computers.first(where: { $0.id == from.computer })
        else { return nil }
        return (from, host)
    }

    /// The clone that the page stands on.
    var coming: StartComing? {
        guard kind == .project, case .coming(let coming)? = goals.other else { return nil }
        return coming
    }
}

/// What the page asks the computers for the ways to begin: where work can
/// begin on each, one's own repositories, what a repository's address leads
/// to, what stands at a folder, what another computer would not get, and how
/// far a clone is.
struct StartAsks: ViewModifier {
    let now: StartNow
    @Environment(Fleet.self) private var fleet

    /// A computer as it can be asked now.
    private struct Asking: Equatable {
        let connection: UUID?
        let what: String
        var again = 0
    }

    /// Those that can be asked, and which connection each is on.
    private var able: [UUID?] {
        fleet.startComputers.filter { $0.canInteract && $0.projects.catalog?.begins == true }.map(\.connectionID)
    }

    private func asking(_ what: String?, again: Int = 0) -> Asking {
        Asking(connection: now.begins ? now.computer?.connectionID : nil, what: what ?? "", again: again)
    }

    func body(content: Content) -> some View {
        let facts = now.facts
        let (look, check, coming, leaves) = (now.looksAt, now.checks, now.coming, now.leaves)
        content
            .task(id: able) { await readAll(facts) }
            .task(id: asking(look.map { $0.address + "\n" + ($0.folder ?? "") }, again: facts.again)) {
                guard let look, let computer = now.computer else { return }
                await facts.look(at: look.address, in: look.folder, on: computer)
            }
            .task(id: asking(check)) {
                guard let check, let computer = now.computer else { return }
                // While a name is typed only the last of them is asked about.
                try? await Task.sleep(for: .milliseconds(250))
                guard !Task.isCancelled else { return }
                await facts.check(check, on: computer)
            }
            .task(
                id: Asking(
                    connection: leaves?.computer.canInteract == true ? leaves?.computer.connectionID : nil,
                    what: leaves?.source.root ?? "")
            ) {
                guard let leaves else { return }
                await facts.readLeft(of: leaves.source.root, on: leaves.computer)
            }
            .task(id: asking(coming?.id)) {
                guard let coming, let computer = now.computer else { return }
                await fleet.follow(coming, on: computer)
            }
    }

    private func readAll(_ facts: StartFacts) async {
        let hosts = fleet.startComputers.filter { $0.canInteract && $0.projects.catalog?.begins == true }
        await withTaskGroup(of: Void.self) { group in
            for host in hosts { group.addTask { await facts.readPlaces(of: host) } }
        }
        // A conversation goes on where it is: nothing is cloned for it.
        guard !Task.isCancelled, now.turning == nil else { return }
        // Of the page's own computer where it is signed in to GitHub, else of
        // one that is: they are the same person's.
        let signed = hosts.filter { facts.places[$0.id]?.gitHub?.nilIfEmpty != nil }
        guard let host = signed.first(where: { $0.id == now.computer?.id }) ?? signed.first else { return }
        await facts.readOwn(on: host)
    }
}

/// What the page asks the person before it goes on: whether a repository that
/// is made on GitHub is for others to see, and which of several folders a
/// project was moved to.
struct StartQuestions: ViewModifier {
    let now: StartNow
    @Environment(Fleet.self) private var fleet

    func body(content: Content) -> some View {
        let draft = now.draft
        content
            .alert(
                Text("Publish \(draft.publishes?.source.name ?? "") to GitHub?"),
                isPresented: Binding(get: { draft.publishes != nil }, set: { if !$0 { draft.publishes = nil } }),
                presenting: draft.publishes
            ) { asked in
                Button("Publish Privately") { fleet.publish(asked.source, visible: false) }
                Button("Publish for Anyone to See") { fleet.publish(asked.source, visible: true) }
                Button("Cancel", role: .cancel) {}
            } message: { asked in
                Text(verbatim: asked.words)
            }
            .alert(
                Text("Which of them is \(now.computer.flatMap { now.title(on: $0) } ?? "")?"),
                isPresented: Binding(get: { !draft.fits.isEmpty }, set: { if !$0 { draft.fits = [] } })
            ) {
                ForEach(draft.fits, id: \.self) { folder in
                    Button(now.short(folder)) {
                        guard let source = now.source, let computer = now.computer else { return }
                        Task { await fleet.relocate(source, to: folder, on: computer) }
                    }
                }
                Button("Another Folder…") {
                    if let computer = now.computer { fleet.panel = .startFrom(.folders(computer.id, .moved)) }
                }
                Button("Cancel", role: .cancel) {}
            }
            .alert(
                Text("That may be another repository"),
                isPresented: Binding(get: { draft.differs != nil }, set: { if !$0 { draft.differs = nil } }),
                presenting: draft.differs
            ) { chosen in
                Button("Use It Anyway") {
                    guard let source = now.source, let computer = now.computer else { return }
                    Task { await fleet.relocate(source, to: chosen.folder, on: computer, anyway: true) }
                }
                Button("Cancel", role: .cancel) {}
            } message: { chosen in
                Text(verbatim: now.short(chosen.folder) + "\n" + ChatWords.sentences(chosen.why))
            }
    }
}

/// A project that is to get a repository on GitHub.
struct StartPublishing: Equatable {
    let source: StartSource
    /// Files in its commits that look like keys, which would go there too.
    let keys: [String]

    var words: String {
        let made = String(
            localized:
                "GitHub makes a repository “\(source.name)” on your account, and what is committed is pushed to it. Its name can be changed on GitHub after."
        )
        guard !keys.isEmpty else { return made }
        let shown = keys.prefix(5).map(ReviewSource.visible).joined(separator: ", ")
        let all = keys.count > 5 ? String(localized: "\(shown) and \(keys.count - 5) more") : shown
        let warns = String(
            localized:
                "Its commits hold files that look like keys: \(all). They go to GitHub with it, and stay in its history."
        )
        return warns + "\n\n" + made
    }
}
