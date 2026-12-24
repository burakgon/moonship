import MoonshipBridge
import SwiftUI

/// One of the places new work can go to, as the card over the field shows
/// it: what it is, and in one line what happens to the files there.
struct StartHalf: Equatable, Identifiable {
    enum Kind: String {
        /// The project's own folder, with the files that are in it now.
        case folder
        /// A new branch, which gets a folder of its own.
        case branch
        /// The folder of a work that is there already.
        case work
    }

    enum Says: Equatable {
        case words(String)
        /// Who is at work there: nobody is kept from starting beside them.
        case busy(String)
        /// The branch chosen, by the name the words give it, and what it
        /// starts from; nil while that is not known.
        case branch(from: String?)
    }

    let kind: Kind
    let symbol, title: String
    let says: Says
    var chosen = true
    /// There is no other: nothing is chosen by a press on it.
    var alone = true
    /// There are more branches to start from: they come with one press more.
    var more = false

    var id: Kind { kind }

    /// Both places as they mostly are, for the room they take.
    static let usual = [
        StartHalf(
            kind: .folder, symbol: "folder", title: "", says: .words(PlaceWords.folder(.branch("main"), changed: nil)),
            alone: false),
        StartHalf(
            kind: .branch, symbol: "arrow.triangle.branch", title: "", says: .words(PlaceWords.branch(from: "main")),
            chosen: false, alone: false),
    ]
}

/// What the places say. Each sentence tells what happens to the files, and
/// nothing the computer has not told.
enum PlaceWords {
    /// A branch's name in a sentence: of a long one its two ends, by which
    /// it is known among those of its kind.
    private static func short(_ name: String) -> String {
        name.count > 28 ? name.prefix(14) + "…" + name.suffix(13) : name
    }

    /// "main", with the ending that says from where, in the language that has one.
    static func from(_ name: String, bundle: Bundle = .main) -> String {
        BranchWords.from(short(name), bundle: bundle)
    }

    /// On what the work in a project's own folder goes on: the branch there,
    /// or the commit where it is on none; and how many files are not
    /// committed, left out until the computer has counted them.
    static func folder(_ head: StartNow.Head?, changed: Int?, bundle: Bundle = .main) -> String {
        let files =
            switch changed ?? 0 {
            case ...0: String(localized: "in your own files", bundle: bundle)
            case 1: String(localized: "with your 1 uncommitted file", bundle: bundle)
            case let count: String(localized: "with your \(count) uncommitted files", bundle: bundle)
            }
        return switch head {
        case .branch(let name)?:
            String(localized: "On \(BranchWords.on(short(name), bundle: bundle)), \(files)", bundle: bundle)
        case .commit(let name)?: String(localized: "On commit \(name), \(files)", bundle: bundle)
        case nil: files.prefix(1).uppercased() + files.dropFirst()
        }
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

    /// A folder that is the only place, and why there are no branches.
    static func alone(_ folder: String, git: Bool, busy: String?, bundle: Bundle = .main) -> String {
        let why =
            git
            ? String(localized: "Make the first commit to start branches.", bundle: bundle)
            : String(localized: "Without Git there are no branches.", bundle: bundle)
        return (busy.map { $0 + "." } ?? String(localized: "Works in \(folder) itself.", bundle: bundle)) + " " + why
    }

    /// Who is at work in a folder: up to two by name, more as a number. They
    /// wait only where every one of them does. nil: nobody is.
    static func busy(_ there: [ListComputer.Worker], bundle: Bundle = .main) -> String? {
        guard let one = there.first else { return nil }
        let waits = there.allSatisfy(\.waits)
        if there.count == 1 {
            return waits
                ? String(localized: "\(one.name) waits for you there", bundle: bundle)
                : String(localized: "\(one.name) is at work there now", bundle: bundle)
        }
        if there.count == 2, one.name != there[1].name {
            return waits
                ? String(localized: "\(one.name) and \(there[1].name) wait for you there", bundle: bundle)
                : String(localized: "\(one.name) and \(there[1].name) are at work there now", bundle: bundle)
        }
        return waits
            ? String(localized: "\(there.count) agents wait for you there", bundle: bundle)
            : String(localized: "\(there.count) agents are at work there now", bundle: bundle)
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
    }

    /// As told with the branches; the list may still say what it was before.
    var head: Head? {
        guard let home else { return nil }
        if let read = branches, read.source == home.id.key, let first = read.bases.first {
            return first.name == "HEAD" ? .commit(first.short) : .branch(first.name)
        }
        return home.branch.nilIfEmpty.map(Head.branch)
    }

    /// Where the work can go: the project's own folder and a new branch, both
    /// always in sight. Where there is nothing to choose there is one, which
    /// says why; and so is the folder of a work that is there already.
    var halves: [StartHalf] {
        guard let computer, let source else { return [] }
        let listing = computer.listing
        if let row {
            let busy = PlaceWords.busy(listing.atWork(in: row.folder))
            return [
                StartHalf(
                    kind: .work, symbol: row.branch.isEmpty ? "folder" : "arrow.triangle.branch",
                    title: ReviewSource.visible(row.name),
                    says: busy.map(StartHalf.Says.busy) ?? .words(PlaceWords.work(on: ReviewSource.visible(row.branch))))
            ]
        }
        let busy = PlaceWords.busy(listing.atWork(in: source.root))
        let folder = String(localized: "Project Folder")
        guard git else {
            let words = PlaceWords.alone(listing.abbreviate(source.root), git: source.isGit, busy: busy)
            return [
                StartHalf(kind: .folder, symbol: "folder", title: folder, says: busy == nil ? .words(words) : .busy(words))
            ]
        }
        let place = place
        let base: String? = if case .from(let branch) = place { branch } else { defaultBranch }
        let branch = StartHalf(
            kind: .branch, symbol: "arrow.triangle.branch", title: String(localized: "New Branch"),
            says: place == .folder ? .words(PlaceWords.branch(from: base)) : .branch(from: base),
            chosen: place != .folder, alone: !sharesFolder, more: place != .folder && (branches?.bases.count ?? 0) > 1)
        guard sharesFolder else { return [branch] }
        return [
            StartHalf(
                kind: .folder, symbol: "folder", title: folder,
                says: busy.map(StartHalf.Says.busy) ?? .words(PlaceWords.folder(head, changed: branches?.changed)),
                chosen: place == .folder, alone: false),
            branch,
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

/// The places on one card over the field, each with what happens to the
/// files there, and a press away.
struct StartPlaces: View {
    /// How the card stands: with sentences of so many lines at most, or by
    /// the names alone.
    enum Form: Hashable {
        case beside(Int)
        /// One under the other: side by side neither would have the width.
        case under(Int)
        case names

        /// From the most the card can say to the least.
        static func all(in type: DynamicTypeSize) -> [Form] {
            type > .xLarge ? [.under(4), .under(2), .under(1), .names] : [.beside(3), .beside(2), .beside(1), .names]
        }
    }

    let places: [StartHalf]
    let form: Form

    var body: some View {
        let (layout, lines) =
            switch form {
            case .beside(let lines): (AnyLayout(HStackLayout(spacing: 4)), lines)
            case .under(let lines): (AnyLayout(VStackLayout(spacing: 4)), lines)
            case .names: (AnyLayout(HStackLayout(spacing: 4)), 0)
            }
        layout {
            ForEach(places) { HalfRow(half: $0, lines: lines) }
        }
        // By their names alone both are written as large.
        .dynamicTypeSize(...(lines == 0 ? .xxLarge : .accessibility5))
        // Both as tall as the taller one.
        .fixedSize(horizontal: false, vertical: true)
        .padding(4)
        .background(Plane.raised, in: .rect(cornerRadius: 21))
        .overlay {
            RoundedRectangle(cornerRadius: 21).strokeBorder(Plane.line, lineWidth: 0.7).allowsHitTesting(false)
        }
    }
}

/// One place on the card. The one chosen stands on its own ground, and has a
/// tick where there is another.
private struct HalfRow: View {
    let half: StartHalf
    /// How many lines its sentence has at most; none: its name alone.
    let lines: Int
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @ScaledMetric(relativeTo: .subheadline) private var sign: CGFloat = 16
    /// From a line's foot to the middle of its small letters.
    @ScaledMetric(relativeTo: .footnote) private var middle: CGFloat = 3.5

    var body: some View {
        Group {
            if half.alone, !half.more {
                face.accessibilityElement(children: .combine)
            } else {
                Button(action: press) { face }.buttonStyle(.plain)
                    .accessibilityHint(half.more ? Text("Shows the branches it can start from") : Text(verbatim: ""))
            }
        }
        .accessibilityAddTraits(half.chosen ? .isSelected : [])
        .accessibilityIdentifier("new-workspace-" + half.kind.rawValue)
        .overlay(alignment: .trailing) { if half.kind == .work { leave } }
    }

    /// Chooses it; pressed once more, a new branch asks from which it starts.
    private func press() {
        if !half.chosen {
            fleet.startDraft.choose(folder: half.kind == .folder)
        } else if half.more {
            fleet.panel = .branches
        }
    }

    private var leave: some View {
        Button("Choose Another Place", systemImage: "xmark") { fleet.startDraft.place = nil }
            .labelStyle(.iconOnly).buttonStyle(.plain)
            .font(.caption.weight(.semibold)).foregroundStyle(Ink.secondary)
            .frame(width: Measure.target, height: Measure.target).contentShape(.rect)
            .accessibilityIdentifier("new-workspace-clear")
    }

    private var face: some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 7) {
                if lines > 0 {
                    Image(systemName: half.symbol).font(.footnote).frame(width: sign).accessibilityHidden(true)
                }
                Text(verbatim: half.title).font(.subheadline.weight(.semibold)).lineLimit(1)
                    .truncationMode(.middle).minimumScaleFactor(0.6)
                Spacer(minLength: 0)
                if half.chosen, !half.alone {
                    Image(systemName: "checkmark").font(.caption2.weight(.bold)).foregroundStyle(Brand.blue)
                        .accessibilityHidden(true)
                }
            }
            if lines > 0 { says.font(.footnote).lineLimit(lines).multilineTextAlignment(.leading) }
        }
        .foregroundStyle(half.chosen ? .primary : Color.primary.opacity(0.8))
        .padding(.leading, 13).padding(.trailing, half.kind == .work ? Measure.target : 9)
        .padding(.top, 8).padding(.bottom, lines > 0 ? 10 : 8)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: lines > 0 ? .topLeading : .leading)
        .background(ground, in: .rect(cornerRadius: 17))
        // The card's edge is its own as well: a finger's height for the name alone.
        .contentShape(Rectangle().inset(by: -4))
        .transformEnvironment(\.wordsGround) { if half.chosen { $0 = .chosen } }
    }

    /// In the light look a grey ground would be too near the card's own.
    private var ground: Color {
        !half.chosen ? .clear : theme.isDark ? .primary.opacity(0.12) : Brand.blue.opacity(0.14)
    }

    private var says: some View {
        ZStack(alignment: .topLeading) {
            // As tall as it is before it is chosen: nothing moves as the
            // branch gets its name.
            if half.kind == .branch {
                Text(verbatim: PlaceWords.branch(from: "main")).hidden().accessibilityHidden(true)
            }
            switch half.says {
            case .words(let words): Text(verbatim: words).foregroundStyle(Ink.secondary)
            case .busy(let words):
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Circle().fill(Ink.waiting).frame(width: 6, height: 6)
                        .alignmentGuide(.firstTextBaseline) { [middle] in $0[VerticalAlignment.center] + middle }
                        .accessibilityHidden(true)
                    Text(verbatim: words).foregroundStyle(Ink.waitingText)
                }
            case .branch(let base): BranchLine(base: base, more: half.more)
            }
        }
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
            NameAndBase(name: name, base: base, more: more)
        } else if more {
            // The arrow goes to the next line with the last word, never alone.
            Text("\(PlaceWords.unnamed(from: base))\u{00A0}\(NameAndBase.arrow)").foregroundStyle(Ink.secondary)
        } else {
            Text(verbatim: PlaceWords.unnamed(from: base)).foregroundStyle(Ink.secondary)
        }
    }
}

/// A new branch's name and what it starts from, on one line, each cut at its
/// end. Where both do not fit it is what it starts from that gives way, down
/// to about the length of "from main"; only then the name does: its words are
/// in the field.
struct NameAndBase: View {
    let name: String
    let base: String?
    let more: Bool
    @ScaledMetric(relativeTo: .footnote) private var least: CGFloat = 80

    var body: some View {
        HelperLine(gap: 4, keeps: least) {
            Text(verbatim: name).foregroundStyle(.primary)
            if base != nil || more {
                HStack(alignment: .firstTextBaseline, spacing: 4) {
                    if let base {
                        let from = PlaceWords.beside(base)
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
