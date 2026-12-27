import MoonshipBridge
import SwiftUI

/// One of the places new work can go to, as it stands over the field: what it
/// is, and in one line what happens to the files there.
struct StartHalf: Equatable, Identifiable {
    enum Kind: String {
        /// The project's own folder, with the files that are in it now.
        case folder
        /// A new branch, which gets a folder of its own.
        case branch
        /// The folder of a work that is there already.
        case work
        /// In no project: the home folder, or another one.
        case home, other
        /// Of a conversation that becomes a project: a folder of its own, or a new one.
        case own, fresh
    }

    enum Says: Equatable {
        /// All there is to say, and shorter ways to say it for where that
        /// has no room.
        case words(String, shorter: [String] = [])
        /// Who is at work there: nobody is kept from starting beside them.
        case busy(String)
        /// The branch chosen, by the name the words give it, and what it
        /// starts from; nil while that is not known.
        case branch(from: String?)
        /// The same in several repositories: where it starts in them, in
        /// words from the fullest to the shortest. That is a branch's name
        /// where all start from one `base`, else how many there are.
        case each(from: [String], base: String?)

        static func ways(_ all: [String]) -> Says { .words(all.first ?? "", shorter: Array(all.dropFirst())) }
    }

    let kind: Kind
    let symbol, title: String
    let says: Says
    var chosen = true
    /// There is no other: nothing is chosen by a press on it.
    var alone = true
    /// There are more branches to start from: they come with one press more.
    var more = false
    /// Of a new branch what it says before it has its name, from the fullest
    /// to the shortest: so tall it is all the while, and nothing moves as it
    /// gets that.
    var holds = [String]()

    var id: Kind { kind }

    /// Both places as they mostly are, for the room they take.
    static let usual = [
        StartHalf(
            kind: .folder, symbol: "folder", title: "", says: .words(PlaceWords.folder(.branch("main"), changed: nil)),
            alone: false),
        StartHalf(
            kind: .branch, symbol: "arrow.triangle.branch", title: "", says: .words(PlaceWords.branch(from: "main")),
            chosen: false, alone: false, holds: [PlaceWords.branch(from: "main")]),
    ]
}

/// What the places say. Each sentence tells what happens to the files, and
/// nothing the computer has not told.
enum PlaceWords {
    /// A branch's name in a sentence: of a long one its two ends, by which
    /// it is known among those of its kind.
    private static func short(_ name: String, to length: Int = 28) -> String {
        name.count > length ? name.prefix(length / 2) + "…" + name.suffix(length / 2 - 1) : name
    }

    /// "main", with the ending that says from where, in the language that has one.
    static func from(_ name: String, bundle: Bundle = .main) -> String {
        BranchWords.from(short(name), bundle: bundle)
    }

    /// On what the work in a project's own folder goes on: the branch there,
    /// or the commit where it is on none; and how many files are not
    /// committed, left out until the computer has counted them.
    static func folder(_ head: StartNow.Head?, changed: Int?, bundle: Bundle = .main) -> String {
        let files = files(changed, bundle: bundle)
        return switch head {
        case .branch(let name)?:
            String(localized: "On \(BranchWords.on(short(name), bundle: bundle)), \(files)", bundle: bundle)
        case .commit(let name)?: String(localized: "On commit \(name), \(files)", bundle: bundle)
        case nil: files.prefix(1).uppercased() + files.dropFirst()
        }
    }

    private static func files(_ changed: Int?, bundle: Bundle) -> String {
        switch changed ?? 0 {
        case ...0: String(localized: "in your own files", bundle: bundle)
        case 1: String(localized: "with your 1 uncommitted file", bundle: bundle)
        case let count: String(localized: "with your \(count) uncommitted files", bundle: bundle)
        }
    }

    /// A pull request as what something starts from: "from pull request #812".
    static func pull(_ number: Int) -> String {
        String(localized: "place.pull %lld", defaultValue: "pull request #\(number)")
    }

    /// A new branch that is not chosen.
    static func branch(from base: String?, bundle: Bundle = .main) -> String {
        base.map {
            String(localized: "From \(from($0, bundle: bundle)), in a folder of its own", bundle: bundle)
        } ?? String(localized: "In a folder of its own", bundle: bundle)
    }

    /// One that is, before a word gives it its name.
    static func unnamed(from base: String?, bundle: Bundle = .main) -> String {
        base.map {
            String(localized: "Named after your task, from \(from($0, bundle: bundle))", bundle: bundle)
        } ?? String(localized: "Named after your task", bundle: bundle)
    }

    /// What the branch starts from, beside its name; and the ending behind
    /// that which says from where, in the language that has one.
    static func beside(_ base: String, bundle: Bundle = .main) -> (words: String, ending: String) {
        (
            String(localized: "branch.from %@", defaultValue: "from \(base)", bundle: bundle),
            String(BranchWords.from(base, bundle: bundle).dropFirst(base.count))
        )
    }

    /// The folder of a work that is there already.
    static func work(on branch: String, bundle: Bundle = .main) -> String {
        branch.isEmpty
            ? String(localized: "In the folder it already has", bundle: bundle)
            : String(
                localized: "On \(BranchWords.on(short(branch), bundle: bundle)), in the folder it already has",
                bundle: bundle)
    }

    /// A folder that is the only place, and why there are no branches. Of
    /// several repositories `lacks` is the one that has no commit yet, ""
    /// where none of them has.
    static func alone(_ folder: String, git: Bool, busy: String?, lacks: String? = nil, bundle: Bundle = .main)
        -> String
    {
        let why =
            switch lacks {
            case _ where !git: String(localized: "Without Git there are no branches.", bundle: bundle)
            case nil: String(localized: "Make the first commit to start branches.", bundle: bundle)
            case ""?:
                String(
                    localized: "Make the first commit in one of its repositories to start branches.", bundle: bundle)
            case let name?:
                String(
                    localized: "Make the first commit in \(name) to start branches.", bundle: bundle)
            }
        return (busy.map { $0 + "." } ?? String(localized: "Works in \(folder) itself.", bundle: bundle)) + " " + why
    }

    /// Who is at work in a folder, or in the repositories `within` it: up to
    /// two by name, more as a number. They wait only where every one of them
    /// does. nil: nobody is.
    static func busy(_ there: [ListComputer.Worker], within: [String] = [], bundle: Bundle = .main) -> String? {
        guard let one = there.first else { return nil }
        let waits = there.allSatisfy(\.waits)
        let place =
            within.isEmpty
            ? String(localized: "place.there", defaultValue: "there", bundle: bundle)
            : RepositoryWords.within(within, bundle: bundle)
        if there.count == 1 {
            return waits
                ? String(localized: "\(one.name) waits for you \(place)", bundle: bundle)
                : String(localized: "\(one.name) is at work \(place) now", bundle: bundle)
        }
        if there.count == 2, one.name != there[1].name {
            return waits
                ? String(localized: "\(one.name) and \(there[1].name) wait for you \(place)", bundle: bundle)
                : String(localized: "\(one.name) and \(there[1].name) are at work \(place) now", bundle: bundle)
        }
        return waits
            ? String(localized: "\(there.count) agents wait for you \(place)", bundle: bundle)
            : String(localized: "\(there.count) agents are at work \(place) now", bundle: bundle)
    }
}

/// The same of a project with several repositories. Where a sentence can be
/// long it comes in several ways, from the fullest to the shortest.
extension PlaceWords {
    /// The names of what is alike, in the order it first came in.
    private static func grouped<Kind: Equatable>(_ all: [(Kind, String)]) -> [(kind: Kind, names: [String])] {
        all.reduce(into: []) { groups, one in
            if let at = groups.firstIndex(where: { $0.kind == one.0 }) {
                groups[at].names.append(one.1)
            } else {
                groups.append((one.0, [one.1]))
            }
        }
    }

    /// What the project's own folders are on, each by its name, and their
    /// files; more than three of them are counted.
    static func folders(
        _ there: [(head: StartNow.Head?, name: String)], changed: Int?, bundle: Bundle = .main
    ) -> [String] {
        let files = files(changed, bundle: bundle)
        let counted =
            (changed ?? 0) > 0
            ? String(localized: "In \(there.count) repositories, \(files)", bundle: bundle)
            : String(localized: "In your own files, in \(there.count) repositories", bundle: bundle)
        guard there.count <= RepositoryWords.named else { return [counted] }
        let on = grouped(there.compactMap { one in one.head.map { ($0, one.name) } }).map { head, within in
            let place =
                switch head {
                case .branch(let name): BranchWords.on(short(name), bundle: bundle)
                case .commit(let name):
                    String(localized: "place.commit %@", defaultValue: "commit \(name)", bundle: bundle)
                }
            return each(place, RepositoryWords.listed(within, bundle: bundle), bundle: bundle)
        }
        guard !on.isEmpty else { return [folder(nil, changed: changed, bundle: bundle)] }
        return [String(localized: "On \(on.joined(separator: ", ")), \(files)", bundle: bundle), counted]
    }

    /// "main in web and server".
    private static func each(_ place: String, _ names: String, bundle: Bundle) -> String {
        String(localized: "place.each %@ %@", defaultValue: "\(place) in \(names)", bundle: bundle)
    }

    /// Where a new branch starts in those that get it, as "from" is followed
    /// by it: from the fullest that can be said of it to the shortest.
    static func starts(_ taking: [StartSeveral.One], bundle: Bundle = .main) -> [String] {
        let groups = grouped(taking.map { ($0.from, $0.short) })
        let count = taking.count
        func counted(_ from: String) -> String {
            String(localized: "\(from), in \(count) repositories", bundle: bundle)
        }
        guard let first = groups.first else { return [] }
        guard groups.count > 1 else {
            let from = from(first.kind, bundle: bundle)
            let named = RepositoryWords.listed(first.names, bundle: bundle)
            return switch count {
            case 1: [String(localized: "\(from), in \(named) alone", bundle: bundle), from]
            case ...RepositoryWords.named:
                [
                    String(localized: "place.in %@ %@", defaultValue: "\(from), in \(named)", bundle: bundle),
                    counted(from), from,
                ]
            default: [counted(from), from]
            }
        }
        let points =
            taking.contains(where: \.commit)
            ? String(
                localized: "place.points %lld", defaultValue: "\(groups.count) starting points", bundle: bundle)
            : String(localized: "place.bases %lld", defaultValue: "\(groups.count) branches", bundle: bundle)
        var ways = [String]()
        if count <= RepositoryWords.named {
            let all = groups.map { group in
                let names = RepositoryWords.listed(group.names, bundle: bundle)
                return each(from(group.kind, bundle: bundle), names, bundle: bundle)
            }
            ways.append(all.joined(separator: ", "))
        }
        if groups.count == 2 {
            // In the language that has one the ending stands at the second alone.
            let second = BranchWords.from(short(groups[1].kind, to: 16), bundle: bundle)
            ways.append(counted(String(localized: "\(short(first.kind, to: 16)) and \(second)", bundle: bundle)))
        }
        return ways + [counted(points), points]
    }

    /// What the branch starts from in one of several.
    static func start(_ base: String, bundle: Bundle = .main) -> String {
        String(localized: "branch.from %@", defaultValue: "from \(from(base, bundle: bundle))", bundle: bundle)
    }

    /// A new branch in several that is not chosen.
    static func branch(each starts: [String], bundle: Bundle = .main) -> [String] {
        starts.map { String(localized: "place.from %@", defaultValue: "From \($0)", bundle: bundle) }
    }
    /// One that is, before a word gives it its name.
    static func unnamed(each starts: [String], bundle: Bundle = .main) -> [String] {
        starts.map {
            String(localized: "place.named %@", defaultValue: "Named after your task, from \($0)", bundle: bundle)
        }
    }
    /// What it starts from, under its name.
    static func beside(each starts: [String], bundle: Bundle = .main) -> [String] {
        starts.map { String(localized: "branch.from %@", defaultValue: "from \($0)", bundle: bundle) }
    }

    /// What becomes of the files beside the repositories in a folder without
    /// Git: they go along, but for those that are too `large`.
    static func along(_ some: Bool, large: [String], bundle: Bundle = .main) -> [String] {
        let goes = String(
            localized: "Files beside the repositories are copied: a change to them stays in this work.", bundle: bundle)
        let names = RepositoryWords.listed(large, bundle: bundle)
        let stay =
            large.count == 1
            ? String(localized: "\(names) is not copied: it is too large.", bundle: bundle)
            : String(localized: "\(names) are not copied: they are too large.", bundle: bundle)
        return (some ? [goes] : []) + (large.isEmpty ? [] : [stay])
    }
}

/// How a computer names the branch of new work after what it is called, by
/// the project's settings, else by those of all its projects.
struct BranchNaming: Equatable {
    /// As `ms/{name}`, or `{user}/{name}`.
    let pattern: String
    /// The person's name on GitHub; empty where the computer has none.
    let user: String

    /// As a computer of before these settings does it.
    static let usual = BranchNaming(pattern: "ms/{name}", user: "")

    init(pattern: String, user: String) {
        self.pattern = pattern
        self.user = user
    }

    /// Of all the settings a computer tells, these two are read and no more.
    init(settings: ChatValue) {
        let told = [settings["branch"], settings["all"]?["branch"], settings["defaults"]?["branch"]]
        let pattern = told.lazy.compactMap { $0?.string }.first ?? Self.usual.pattern
        self.init(
            pattern: pattern.contains("{name}") ? pattern : Self.usual.pattern, user: settings["user"]?.string ?? "")
    }

    /// nil where only the computer can tell it: it names no person here.
    func name(_ title: String) -> String? {
        guard !user.isEmpty || !pattern.contains("{user}") else { return nil }
        return pattern.replacing("{user}", with: user).replacing("{name}", with: WorkspaceProject.slug(title))
    }
}

extension StartNow {
    /// What is checked out in the project's own folder.
    enum Head: Equatable {
        case branch(String)
        /// On no branch: the commit, as short as Git writes it.
        case commit(String)

        init(_ base: WorkspaceBase) {
            self = base.name == WorkspaceBase.head ? .commit(base.short) : .branch(base.name)
        }
    }

    /// As told with the branches; the list may still say what it was before.
    var head: Head? {
        guard let home else { return nil }
        if let read = branches, read.source == home.id.key, let first = read.bases.first { return Head(first) }
        return home.on.nilIfEmpty.map(Head.branch)
    }

    /// The same in each of several repositories that is there, by its name.
    private var heads: [(head: Head?, name: String)] {
        guard let home else { return [] }
        let read = branches?.source == home.id.key ? several : nil
        return home.repos.filter { !$0.isMissing }.map { one in
            let here = read?.ones.first { $0.id == one.id }?.here
            return (here.map(Head.init) ?? one.branch.nilIfEmpty.map(Head.branch), home.repos.short(one))
        }
    }

    /// Who is at work in the project's own folders, and in which of its
    /// repositories where nobody is in the one that agents start in.
    private var workers: (who: [ListComputer.Worker], within: [String]) {
        guard let computer, let source else { return ([], []) }
        let listing = computer.listing
        let own = listing.atWork(in: source.root)
        let all = home?.repos ?? []
        let others = all.filter { !$0.source.utf8.elementsEqual(source.root.utf8) }
            .map { (name: all.short($0), who: listing.atWork(in: $0.source)) }.filter { !$0.who.isEmpty }
        return (own + others.flatMap(\.who), own.isEmpty ? others.map(\.name) : [])
    }
    /// Someone is at work in the project's own folders.
    var busy: Bool { !workers.who.isEmpty }

    /// Where the work can go: the project's own folder and a new branch, both
    /// always in sight. Where there is nothing to choose there is one, which
    /// says why; and so is the folder of a work that is there already.
    var halves: [StartHalf] {
        if turning != nil, kind == .new { return turnHalves }
        guard scene.places else { return [] }
        if goals.kind == .none { return looseHalves }
        guard let computer, let source else { return awaitedHalves }
        let listing = computer.listing
        if let row {
            let busy = PlaceWords.busy(listing.atWork(in: row.folder))
            return [
                StartHalf(
                    kind: .work, symbol: row.on.isEmpty ? "folder" : "arrow.triangle.branch",
                    title: ReviewSource.visible(row.name),
                    says: busy.map(StartHalf.Says.busy) ?? .words(PlaceWords.work(on: ReviewSource.visible(row.on))))
            ]
        }
        let there = workers
        let busy = PlaceWords.busy(there.who, within: there.within)
        let folder = String(localized: "Project Folder")
        let several = several
        guard git else {
            let words = PlaceWords.alone(
                listing.abbreviate(source.root), git: source.holdsGit, busy: busy,
                lacks: several.map { $0.lacks ?? "" })
            return [
                StartHalf(kind: .folder, symbol: "folder", title: folder, says: busy == nil ? .words(words) : .busy(words))
            ]
        }
        let place = place
        let chosen = place != .folder
        let says: StartHalf.Says
        var holds = [PlaceWords.branch(from: "main")]
        if let several {
            let starts = PlaceWords.starts(several.taking)
            let bases = Set(several.taking.map(\.from))
            says =
                !chosen
                ? .ways(PlaceWords.branch(each: starts))
                // A conversation has no words that name its branch.
                : turning != nil
                    ? .ways(PlaceWords.unnamed(each: starts))
                    : .each(from: starts, base: bases.count == 1 ? bases.first : nil)
            holds = PlaceWords.unnamed(each: starts)
        } else {
            let base: String? = if case .from(let branch) = place { branch } else { defaultBranch }
            says =
                !chosen
                ? .words(PlaceWords.branch(from: base))
                : turning != nil ? .words(PlaceWords.unnamed(from: base)) : .branch(from: base)
            // A pull request that led there is what it starts from.
            if let pull = fetches?.pull {
                let from = PlaceWords.pull(pull)
                return [
                    StartHalf(
                        kind: .folder, symbol: "folder", title: folder,
                        says: busy.map(StartHalf.Says.busy)
                            ?? .words(PlaceWords.folder(head, changed: branches?.changed)),
                        chosen: false, alone: false),
                    StartHalf(
                        kind: .branch, symbol: "arrow.triangle.branch", title: String(localized: "New Branch"),
                        says: .words(String(localized: "Named after your task, from \(from)")), alone: false),
                ]
            }
        }
        let branch = StartHalf(
            kind: .branch, symbol: "arrow.triangle.branch", title: String(localized: "New Branch"), says: says,
            chosen: chosen, alone: !sharesFolder,
            more: chosen && turning == nil && (several != nil || (branches?.bases.count ?? 0) > 1), holds: holds)
        guard sharesFolder else { return [branch] }
        let heads = heads
        let on =
            heads.count > 1
            ? PlaceWords.folders(heads, changed: branches?.changed)
            : [PlaceWords.folder(head, changed: branches?.changed)]
        return [
            StartHalf(
                kind: .folder, symbol: "folder", title: folder, says: busy.map(StartHalf.Says.busy) ?? .ways(on),
                chosen: !chosen, alone: false),
            branch,
        ]
    }

    /// What a conversation becomes a project with: a folder that it has, or
    /// a new one. Where it has none there is nothing to choose.
    private var turnHalves: [StartHalf] {
        guard let turning, let look = turning.look, let own = turning.offered else { return [] }
        return [
            StartHalf(
                kind: .own, symbol: "folder", title: ReviewSource.visible(own.name),
                says: .words(TurnWords.has(own, more: look.own.count - 1)), chosen: turning.own != nil, alone: false),
            StartHalf(
                kind: .fresh, symbol: "plus", title: String(localized: "New Folder"),
                says: .words(
                    places?.git == false
                        ? String(localized: "Empty, without Git") : String(localized: "Empty, with Git")),
                chosen: turning.own == nil && !turning.neither, alone: false),
        ]
    }

    /// In no project: the home folder, and another one, which is asked for.
    private var looseHalves: [StartHalf] {
        // One of a computer that is not here any more is no choice of this one.
        let other = gone ? nil : goals.loose.folder
        let usual = short(places?.usual ?? "~/Developer")
        return [
            StartHalf(
                kind: .home, symbol: "house", title: String(localized: "Home Folder"),
                says: .words(String(localized: "Your own files. Changes can’t be taken back")),
                chosen: other == nil && !gone, alone: false),
            StartHalf(
                kind: .other, symbol: "folder",
                title: other.map { ReviewSource.visible(FolderPath.name($0)) } ?? String(localized: "Another Folder…"),
                says: .words(
                    other.map { ReviewSource.visible(short($0)) }
                        ?? String(localized: "\(usual), Downloads or any other")),
                chosen: other != nil, alone: false),
        ]
    }

    /// In what the list does not have yet: a folder that is added, or a
    /// repository that is cloned.
    private var awaitedHalves: [StartHalf] {
        let folder = String(localized: "Project Folder")
        func alone(_ words: String) -> [StartHalf] {
            [StartHalf(kind: .folder, symbol: "folder", title: folder, says: .words(words))]
        }
        let own: String
        var base: String?
        if case .folder(let folder)? = goals.other {
            guard folder.git != false else {
                return alone(String(localized: "In your own files. Without Git there are no branches."))
            }
            own = PlaceWords.folder(nil, changed: nil)
        } else {
            guard let clone = goals.clone else { return [] }
            let look = look(of: clone)
            guard look?.state != .empty else {
                return alone(String(localized: "It is empty, so there is no branch to start from."))
            }
            let want = want(of: clone)
            let branch = want.branch ?? look?.main
            base = want.pull.map(PlaceWords.pull) ?? branch.map { PlaceWords.from($0) }
            own =
                clone.from != nil
                ? String(localized: "As pushed to \(clone.place.shown)")
                : branch.map { String(localized: "On \(BranchWords.on($0))") }
                    ?? String(localized: "On its default branch")
        }
        let chosen = place != .folder
        let from = base ?? String(localized: "place.default", defaultValue: "its default branch")
        return [
            StartHalf(
                kind: .folder, symbol: "folder", title: folder, says: .words(own), chosen: !chosen, alone: false),
            StartHalf(
                kind: .branch, symbol: "arrow.triangle.branch", title: String(localized: "New Branch"),
                says: .words(
                    chosen
                        ? String(localized: "Named after your task, from \(from)")
                        : String(localized: "From \(from), in a folder of its own")),
                chosen: chosen, alone: false),
        ]
    }

    /// What the branch for `words` will be called: by the first name that is
    /// free there, as a start tries them. nil before a word is written, and
    /// while the computer has not told how it names one.
    func branch(for words: String) -> String? {
        guard let naming = branches?.naming, !words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return nil
        }
        let listed = (computer?.projects.catalog?.workspaces ?? []).filter { $0.root == source?.root }
        let taken = Set((branches?.bases ?? []).filter { !$0.remote }.map { $0.name.lowercased() })
        let names = WorkspaceTitle.names(words, used: Set(listed.map { $0.name.lowercased() })).compactMap(naming.name)
        return names.first { !taken.contains($0.lowercased()) } ?? names.first
    }
}

// MARK: On the page

/// The places over the field, each a piece of its own with what happens to
/// the files there, and a press away.
struct StartPlaces: View {
    /// How they stand: with sentences of so many lines at most, or by the
    /// names alone.
    enum Form: Hashable {
        case beside(Int)
        /// One under the other: side by side neither would have the width.
        case under(Int)
        case names

        /// From the most they can say to the least.
        static func all(in type: DynamicTypeSize) -> [Form] {
            type > .xLarge ? [.under(4), .under(2), .under(1), .names] : [.beside(3), .beside(2), .beside(1), .names]
        }
    }

    let places: [StartHalf]
    let form: Form
    /// They stand in a card, where the one that is not chosen has no ground of its own.
    var bare = false

    var body: some View {
        let (layout, lines) =
            switch form {
            case .beside(let lines): (AnyLayout(HStackLayout(spacing: 6)), lines)
            case .under(let lines): (AnyLayout(VStackLayout(spacing: 6)), lines)
            case .names: (AnyLayout(HStackLayout(spacing: 6)), 0)
            }
        layout {
            ForEach(places) { HalfRow(half: $0, lines: lines, bare: bare) }
        }
        // By their names alone both are written as large.
        .dynamicTypeSize(...(lines == 0 ? .xxLarge : .accessibility5))
        // Both as tall as the taller one.
        .fixedSize(horizontal: false, vertical: true)
    }
}

/// One place. The one chosen stands on a lighter ground, and has a tick where
/// there is another.
private struct HalfRow: View {
    let half: StartHalf
    /// How many lines its sentence has at most; none: its name alone.
    let lines: Int
    let bare: Bool
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @ScaledMetric(relativeTo: .subheadline) private var sign: CGFloat = 16
    /// From a line's foot to the middle of its small letters.
    @ScaledMetric(relativeTo: .footnote) private var middle: CGFloat = 3.5

    var body: some View {
        Group {
            if half.alone, !half.more {
                face.accessibilityElement(children: .combine)
            } else if half.kind == .other {
                Menu {
                    StartLooseFolders()
                } label: {
                    face
                }
                .buttonStyle(.plain)
            } else {
                Button(action: press) { face }.buttonStyle(.plain).accessibilityHint(hint)
            }
        }
        .accessibilityAddTraits(half.chosen ? .isSelected : [])
        .accessibilityIdentifier("new-workspace-" + half.kind.rawValue)
        .overlay(alignment: .trailing) { if half.kind == .work { leave } }
    }

    /// What one more press does.
    private var hint: Text {
        guard half.more else { return Text(verbatim: "") }
        guard case .each = half.says else { return Text("Shows the branches it can start from") }
        return Text("Shows its repositories, and the branches it can start from in each")
    }

    /// Chooses it; pressed once more, a new branch asks from which it starts.
    private func press() {
        if half.kind == .home {
            fleet.startDraft.choose(loose: nil, on: StartNow(fleet).computer?.id)
        } else if half.kind == .own || half.kind == .fresh {
            fleet.become(half.kind == .own ? fleet.turns?.offered?.folder : nil)
        } else if !half.chosen {
            fleet.pageDraft.choose(folder: half.kind == .folder)
        } else if half.more {
            fleet.panel = .branches
        }
    }

    private var leave: some View {
        Button("Choose Another Place", systemImage: "xmark") { fleet.pageDraft.place = nil }
            .labelStyle(.iconOnly).buttonStyle(.plain)
            .font(.caption.weight(.semibold)).foregroundStyle(Ink.secondary)
            .frame(width: Measure.target, height: Measure.target).contentShape(.rect)
            .accessibilityIdentifier("new-workspace-clear")
    }

    private var face: some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 7) {
                Image(systemName: half.symbol).font(.footnote).frame(width: sign).accessibilityHidden(true)
                Text(verbatim: half.title).font(.subheadline.weight(.semibold)).lineLimit(1)
                    .truncationMode(.middle).minimumScaleFactor(0.6)
                // By its name alone it still says that somebody is at work there.
                if lines == 0, case .busy(let words) = half.says {
                    Circle().fill(Ink.waiting).frame(width: 6, height: 6)
                        .accessibilityLabel(Text(verbatim: words))
                }
                Spacer(minLength: 0)
                if half.chosen, !half.alone {
                    Image(systemName: "checkmark").font(.caption2.weight(.bold)).foregroundStyle(Brand.blue)
                        .accessibilityHidden(true)
                }
            }
            if lines > 0 { says.font(.footnote).lineLimit(lines).multilineTextAlignment(.leading) }
        }
        .foregroundStyle(half.chosen ? .primary : Color.primary.opacity(0.8))
        .padding(.leading, 11).padding(.trailing, half.kind == .work ? Measure.target : 9)
        .padding(.top, 8).padding(.bottom, lines > 0 ? 10 : 8)
        .frame(
            maxWidth: .infinity, minHeight: Measure.target, maxHeight: .infinity,
            alignment: lines > 0 ? .topLeading : .leading
        )
        .background(ground, in: .rect(cornerRadius: Measure.corner))
        .contentShape(.rect)
        .transformEnvironment(\.wordsGround) { if half.chosen { $0 = .chosen } }
    }

    /// In the light look a second grey would be too near the first.
    private var ground: AnyShapeStyle {
        guard half.chosen, !half.alone else {
            return bare && !half.alone ? AnyShapeStyle(.clear) : AnyShapeStyle(Plane.raised)
        }
        return AnyShapeStyle(theme.isDark ? Color.primary.opacity(0.2) : Brand.blue.opacity(0.14))
    }

    private var says: some View {
        ZStack(alignment: .topLeading) {
            // As tall as it is before it is chosen: nothing moves as the
            // branch gets its name.
            if !half.holds.isEmpty { Ways(all: half.holds, lines: lines).hidden().accessibilityHidden(true) }
            switch half.says {
            case .words(let words, let shorter):
                Ways(all: [words] + shorter, lines: lines).foregroundStyle(Ink.secondary)
            case .busy(let words):
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Circle().fill(Ink.waiting).frame(width: 6, height: 6)
                        .alignmentGuide(.firstTextBaseline) { [middle] in $0[VerticalAlignment.center] + middle }
                        .accessibilityHidden(true)
                    Text(verbatim: words).foregroundStyle(Ink.waitingText)
                }
            case .branch(let base): BranchLine(base: base, more: half.more)
            case .each(let starts, let base): EachLine(starts: starts, base: base, more: half.more, lines: lines)
            }
        }
    }
}

/// A sentence in the fullest of its ways that has room in so many lines, all
/// of it. Where even the shortest has too little its arrow gives way, and
/// only then its end. Read aloud it is the fullest.
private struct Ways: View {
    let all: [String]
    var more = false
    let lines: Int

    var body: some View {
        if all.count == 1 {
            Branching(words: all[0], more: more)
        } else {
            Fullest(lines: lines) {
                ForEach(all, id: \.self) { way in Branching(words: way, more: more).lineLimit(nil) }
                Branching(words: all.last ?? "", more: false).lineLimit(lines)
            }
            .accessibilityElement(children: .ignore).accessibilityLabel(Text(verbatim: all.first ?? ""))
        }
    }
}

/// The first of what it holds that is no taller than so many lines, else the
/// last.
private struct Fullest<Content: View>: View {
    let lines: Int
    @ViewBuilder let ways: Content

    var body: some View {
        Room(lines: lines) {
            Text(verbatim: " ").lineLimit(lines, reservesSpace: true).hidden().accessibilityHidden(true)
            ViewThatFits(in: .vertical) { ways }
        }
    }

    /// Offers the second the height of the first, whatever there is.
    private struct Room: Layout {
        let lines: Int

        private func offer(_ width: CGFloat?, _ subviews: Subviews) -> ProposedViewSize {
            let high = subviews[0].sizeThatFits(ProposedViewSize(width: width, height: nil)).height
            // Lines with a sign in them are a little taller than those of
            // words alone: half a line more lets in all of them, and never
            // another.
            return ProposedViewSize(width: width, height: high + high / CGFloat(max(lines, 1)) / 2)
        }

        func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
            subviews[1].sizeThatFits(offer(proposal.width, subviews))
        }

        func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
            subviews[0].place(at: bounds.origin, proposal: .zero)
            subviews[1].place(at: bounds.origin, proposal: offer(proposal.width ?? bounds.width, subviews))
        }
    }
}

/// Words, and behind them the arrow of what one more press opens where there
/// is `more`.
private struct Branching: View {
    let words: String
    let more: Bool

    var body: some View {
        // The arrow goes to the next line with the last word, never alone.
        if more { Text("\(words)\u{00A0}\(NameAndBase.arrow)") } else { Text(verbatim: words) }
    }
}

/// What a new branch that is chosen says: its name, as the words in the
/// field give it while they are written, and what it starts from.
private struct BranchLine: View {
    let base: String?
    let more: Bool
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let name = StartNow(fleet).branch(for: fleet.startDraft.words) {
            NameAndBase(name: name, from: base.map { PlaceWords.beside($0) }, more: more)
        } else {
            Branching(words: PlaceWords.unnamed(from: base), more: more).foregroundStyle(Ink.secondary)
        }
    }
}

/// What a new branch in several repositories says once it is chosen: its
/// name, which has a line of its own here, and under it where it starts in
/// them. With one line left both share that, as with one repository.
private struct EachLine: View {
    let starts: [String]
    /// The branch all of them start from, where that is one.
    let base: String?
    let more: Bool
    let lines: Int
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let name = StartNow(fleet).branch(for: fleet.startDraft.words) {
            let ways = PlaceWords.beside(each: starts)
            Fullest(lines: lines) {
                ForEach(lines > 1 ? ways : [], id: \.self) { way in
                    VStack(alignment: .leading, spacing: 0) {
                        Text(verbatim: name).lineLimit(1)
                        Branching(words: way, more: more).lineLimit(nil).foregroundStyle(Ink.secondary)
                    }
                }
                NameAndBase(
                    name: name, from: base.map { PlaceWords.beside($0) } ?? ways.last.map { ($0, "") }, more: more,
                    cut: base != nil)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: ([name] + ways.prefix(1)).joined(separator: ", ")))
        } else {
            Ways(all: PlaceWords.unnamed(each: starts), more: more, lines: lines).foregroundStyle(Ink.secondary)
        }
    }
}

/// A new branch's name and what it starts from, on one line, each cut at its
/// end. Where both do not fit it is what it starts from that gives way, down
/// to about the length of "from main"; only then the name does: its words are
/// in the field.
struct NameAndBase: View {
    let name: String
    /// "from main", as `PlaceWords.beside` has it.
    let from: (words: String, ending: String)?
    let more: Bool
    /// Not cut, it stands there whole or not at all: "from 2 branches" says
    /// nothing in part.
    var cut = true
    @ScaledMetric(relativeTo: .footnote) private var least: CGFloat = 80

    var body: some View {
        if cut {
            line(from)
        } else {
            ViewThatFits(in: .horizontal) {
                line(from)
                line(nil)
            }
        }
    }

    private func line(_ from: (words: String, ending: String)?) -> some View {
        HelperLine(gap: 4, keeps: least) {
            Text(verbatim: name).foregroundStyle(.primary)
            if from != nil || more {
                HStack(alignment: .firstTextBaseline, spacing: 4) {
                    if let from {
                        HStack(alignment: .firstTextBaseline, spacing: 0) {
                            Text(verbatim: from.words).accessibilityLabel(Text(verbatim: from.words + from.ending))
                            // Stands where the name is cut too: it says what that is.
                            Text(verbatim: from.ending).fixedSize().accessibilityHidden(true)
                        }
                    }
                    if more { Self.arrow.fixedSize().accessibilityHidden(true) }
                }
                .foregroundStyle(Ink.secondary)
            }
        }
        .lineLimit(1)
    }

    fileprivate static var arrow: Text {
        Text(Image(systemName: "chevron.down")).font(.caption2.weight(.semibold).scaled(by: 0.8))
    }
}

/// The folders for work in no project: those of the computer that are for
/// all sorts of things, or any other.
private struct StartLooseFolders: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let now = StartNow(fleet)
        let chosen = now.gone ? nil : now.goals.loose.folder
        let general = now.places?.general ?? []
        // One chosen elsewhere stands among them.
        let all = general + [chosen].compactMap { $0 }.filter { !general.contains($0) }
        Section {
            ForEach(all, id: \.self) { folder in
                Toggle(
                    isOn: Binding(get: { folder == chosen }, set: { _ in choose(folder, now) })
                ) {
                    Label {
                        Text(verbatim: ReviewSource.visible(now.short(folder)))
                    } icon: {
                        Image(systemName: "folder")
                    }
                }
            }
        }
        if let computer = now.computer, computer.canInteract {
            Section {
                Button("Choose Folder…", systemImage: "folder") {
                    fleet.panel = .startFrom(.folders(computer.id, .loose))
                }
            }
        }
    }

    private func choose(_ folder: String, _ now: StartNow) {
        fleet.startDraft.choose(loose: folder, on: now.computer?.id)
    }
}
