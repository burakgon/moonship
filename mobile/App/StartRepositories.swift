import MoonshipBridge
import SwiftUI

// New work in a project with several repositories: each that is ticked gets
// the branch, from a starting point of its own. Their computer says which
// can, and where each starts; a person changes both on the sheet that one
// more press on "New Branch" opens. A project with one repository has none
// of this.

/// What a person chose of them for what is written, kept with it. The
/// repositories go by their ids in the project.
struct StartTicks: Codable, Hashable {
    /// Those that get the branch; nil until a tick was turned by hand: they
    /// are as the computer has them until then.
    var on: Set<String>?
    /// The branch it starts from in those one was chosen for, by its name
    /// there.
    var from = [String: String]()

    init(on: Set<String>? = nil, from: [String: String] = [:]) {
        self.on = on
        self.from = from
    }

    /// Each goes on from the branch that the work `item` has there. The own
    /// one of `project`, the row of its own folder, goes on from it too where
    /// the work was made before there were others. nil where the project has
    /// one.
    init?(goingOnFrom item: ProjectWorkspace, in project: ProjectWorkspace?) {
        guard let all = project?.repos, all.count > 1 else { return nil }
        let has = item.repos.isEmpty ? [(item.root, item.branch)] : item.repos.map { ($0.source, $0.branch) }
        for one in all {
            guard let branch = has.first(where: { $0.0.utf8.elementsEqual(one.source.utf8) })?.1 else { continue }
            from[one.id.word] = branch.nilIfEmpty ?? WorkspaceBase.head
        }
    }
}

extension WorkspaceBase {
    /// What a branch is called where none is checked out, but a commit.
    static let head = "HEAD"
}

extension [WorkspaceBase] {
    /// The branch of a name: the computer's own before that of a remote.
    func named(_ name: String) -> WorkspaceBase? {
        first { $0.name == name && !$0.remote } ?? first { $0.name == name }
    }
}

extension StartDraft.Branches {
    /// As a computer told them of the project of `source`. What it counts of
    /// one that shows one repository is of that row's own folder.
    init(_ source: ProjectWorkspace, on computer: UUID, _ told: ProjectBases) {
        let own = !told.repos.isEmpty || source.folder.utf8.elementsEqual(source.root.utf8)
        self.init(
            computer: computer, root: source.root, source: source.id.key, bases: told.bases,
            changed: own ? told.changed : nil, repos: told.repos, beside: told.beside, left: told.left)
    }
}

/// The repositories of a project as new work would get a branch in them now,
/// by what their computer told and what a person chose.
struct StartSeveral {
    struct One: Identifiable {
        /// Its id in the project, by which a start names it.
        let id: ProjectID
        /// What its branches are asked for by: its id in the work that the
        /// page is of, where that has it.
        let asks: ProjectID
        let name: String
        /// The same as a row and a sentence of the card say it.
        let short: String
        /// The project's own, in which its agents start.
        let own: Bool
        fileprivate(set) var ticked: Bool
        /// Why no branch can start there, in the computer's words.
        let why: String
        /// What it starts from where nothing is chosen, and what is checked
        /// out where the page is of.
        let usual, here: WorkspaceBase?
        /// The branch chosen for it, by its name.
        let chosen: String?
        /// The way to it in the new work from where its agent starts; ""
        /// where its computer does not say.
        let at: String

        /// It starts from a commit no branch is at.
        var commit: Bool { (chosen ?? usual?.name) == WorkspaceBase.head }
        /// What it starts from, as a person knows it: a branch by its name,
        /// the default one by its own wherever its newest commit is, and a
        /// commit by the start of its number.
        var from: String {
            if commit { return String(((chosen == nil ? usual : here)?.short ?? "").prefix(7)) }
            return chosen ?? usual.map { Onward.plain($0.name) } ?? ""
        }
        func starts(from base: WorkspaceBase) -> Bool { base.name == chosen ?? usual?.name }

        /// Its files as they are on that branch, each by the way `at` to it.
        func files(at: String) -> StartFiles? {
            guard let name = chosen ?? usual?.name else { return nil }
            let base = [usual, here].compactMap { $0 }.first { $0.name == name }
            return StartFiles(id: asks, at: at, key: base?.id, branch: base == nil ? name : nil)
        }
    }

    /// Why the tick of one stays as it is.
    enum Fixed {
        /// Every new branch is made in the project's own.
        case own
        /// It is made in one at least.
        case last
        /// None can start there.
        case never
    }

    let ones: [One]
    /// What lies beside them in a folder without Git: what goes along into
    /// the folder of new work, and what is too large for that.
    let beside, left: [String]
    /// The branches that came along are of this one.
    let first: ProjectID?
    private let chosen: StartTicks

    /// What `told` says of the row `source`, which the page is of; `project`
    /// is the row of the project's own folder. nil where one is told, or
    /// none. `place`: a branch that was chosen while the project had one is
    /// what the first of them starts from.
    init?(
        _ told: StartDraft.Branches, of source: ProjectWorkspace, in project: ProjectWorkspace?, ticks: StartTicks?,
        place: StartPlace?
    ) {
        guard told.repos.count > 1, let front = told.repos.first else { return nil }
        var chosen = ticks ?? StartTicks()
        if case .from(let name) = place, chosen.from[front.id.word] == nil { chosen.from[front.id.word] = name }
        let all = told.repos.enumerated().map { at, one in
            let known = project.flatMap { row in
                row.repos.first { $0.id == one.id } ?? row.repos.first { $0.name == one.name }
            }
            let there =
                source.repos.first { mine in known.map { mine.source.utf8.elementsEqual($0.source.utf8) } ?? false }
                ?? source.repos.first { $0.name == one.name }
            let own = at == 0 && (project ?? source).isGit
            return One(
                id: one.id, asks: there?.id ?? (own && source.repos.isEmpty ? source.id : one.id), name: one.name,
                short: RepositoryWords.short(one.name, among: told.repos.map(\.name)), own: own,
                ticked: one.why.isEmpty && (own || chosen.on?.contains(one.id.word) ?? one.ticked), why: one.why,
                usual: one.from, here: one.here, chosen: chosen.from[one.id.word], at: one.at)
        }
        // Somewhere it has to be.
        var ones = all
        if !all.contains(where: \.ticked), let first = all.firstIndex(where: \.why.isEmpty) {
            ones[first].ticked = true
        }
        self.ones = ones
        self.chosen = chosen
        beside = told.beside
        left = told.left
        first = (told.repos.first(where: \.ticked) ?? front).id
    }

    var taking: [One] { ones.filter(\.ticked) }

    /// Nothing is committed where a branch has to start: in the project's
    /// own, or in any of them where its folder is in no Git.
    var stuck: Bool {
        ones.first(where: \.own).map { !$0.why.isEmpty } ?? ones.allSatisfy { !$0.why.isEmpty }
    }
    /// The project's own, where it is the one that keeps the others from
    /// starting.
    var lacks: String? { ones.first { $0.own && !$0.why.isEmpty }?.short }

    /// What "@" names files of in the new work: of the project's own, or of
    /// what goes along from the folder `source` where that is in no Git, and
    /// then of the others that get the branch.
    func files(in source: ProjectID) -> [StartFiles]? {
        let own = ones.first(where: \.own)
        guard let first = own.map({ $0.files(at: "") }) ?? StartFiles(id: source) else { return nil }
        return [first] + taking.filter { !$0.own && !$0.at.isEmpty }.compactMap { $0.files(at: $0.at) }
    }

    func fixed(_ one: One) -> Fixed? {
        if !one.why.isEmpty { return .never }
        if one.own { return .own }
        return one.ticked && taking.count == 1 ? .last : nil
    }

    /// What is chosen once the tick of `one` was turned.
    func turned(_ one: One) -> StartTicks {
        var on = Set(taking.map(\.id.word))
        if fixed(one) == nil, on.remove(one.id.word) == nil { on.insert(one.id.word) }
        return StartTicks(on: on, from: chosen.from)
    }

    /// The same once `one` is to start from `base`.
    func starting(_ one: One, from base: WorkspaceBase) -> StartTicks {
        var next = chosen
        next.from[one.id.word] = base.name == one.usual?.name ? nil : base.name
        return next
    }

    /// What is asked for, as it is kept with the words. `named`: the next new
    /// branch is made in the same ones.
    func asked(named: Bool) -> StartTicks {
        StartTicks(on: named ? Set(taking.map(\.id.word)) : chosen.on, from: chosen.from)
    }
}

// MARK: On its sheet

/// What one more press on "New Branch" opens: every branch of the project,
/// on the computer and on its remotes, to find the one that new work starts
/// from. Of several repositories these come first, each with a tick, and the
/// branches of each are behind its row.
struct BranchPicker: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let now = StartNow(fleet)
        let bases = now.branches?.bases ?? []
        if let several = now.several {
            RepositoryPicker(several: several, bases: bases)
        } else {
            let first = now.defaultBase?.name
            let place = { (base: WorkspaceBase) in base.name == first ? StartPlace.main : .from(base.name) }
            BranchList(all: bases) {
                now.place == place($0)
            } choose: {
                fleet.startDraft.place = place($0)
                fleet.panel = nil
            }
            .sheetTitle("Other Branch")
        }
    }
}

/// Branches, with a field that finds one by its name.
private struct BranchList: View {
    /// nil until they are read.
    let all: [WorkspaceBase]?
    let chosen: (WorkspaceBase) -> Bool
    let choose: (WorkspaceBase) -> Void
    @State private var query = ""

    var body: some View {
        let search = CommandSearch(query)
        let found = (all ?? []).filter { search.isEmpty || search.score($0.name) != nil }
        List(found) { base in
            let taken = chosen(base)
            Button {
                choose(base)
            } label: {
                HStack(spacing: 12) {
                    Image(systemName: base.remote ? "cloud" : "arrow.triangle.branch")
                        .foregroundStyle(Ink.secondary).frame(width: 24)
                    (base.name == WorkspaceBase.head ? Text("Current commit") : Text(verbatim: base.name))
                        .lineLimit(2).truncationMode(.middle)
                    Spacer(minLength: 6)
                    if taken {
                        Image(systemName: "checkmark").font(.body.weight(.semibold)).foregroundStyle(Brand.blue)
                    } else {
                        Text(verbatim: base.short).font(.footnote.monospaced()).foregroundStyle(Ink.tertiary)
                    }
                }
                .contentShape(.rect)
            }
            .foregroundStyle(.primary)
            .accessibilityAddTraits(taken ? .isSelected : [])
            .accessibilityIdentifier("branch-" + base.name)
            .listRowBackground(Color.clear).listSectionSeparator(.hidden, edges: .top)
        }
        .listStyle(.plain).clearTop().scrollContentBackground(.hidden)
        .overlay { if all != nil, found.isEmpty { ContentUnavailableView.search(text: query) } }
        .searchable(
            text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: Text("Find a branch")
        )
        .literalInput()
    }
}

/// The repositories, each with its tick and with what the branch starts from
/// in it.
private struct RepositoryPicker: View {
    let several: StartSeveral
    /// The branches of the first that gets one.
    let bases: [WorkspaceBase]
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    /// The one whose branches are looked through.
    @State private var opened: Data?

    var body: some View {
        let words = ChangesRow.words
        List {
            ForEach(several.ones) { one in
                RepositoryTick(one: one, why: why(one)) {
                    choose(several.turned(one))
                } open: {
                    opened = one.id.key
                }
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                .listSectionSeparator(.hidden, edges: .top)
                .alignmentGuide(.listRowSeparatorLeading) { _ in words }
            }
            let notes = PlaceWords.along(!several.beside.isEmpty, large: several.left)
            if !notes.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(notes, id: \.self) { Text(verbatim: $0) }
                }
                .font(.footnote).foregroundStyle(Ink.secondary)
                .padding(.vertical, 8)
                .listRowBackground(Color.clear).listRowSeparator(.hidden)
            }
        }
        .listStyle(.plain).clearTop().scrollContentBackground(.hidden)
        .navigationDestination(item: $opened) { key in
            if let one = several.ones.first(where: { $0.id.key == key }) {
                BranchesOf(one: one, told: one.id == several.first ? bases : nil) { base in
                    choose(several.starting(one, from: base))
                    opened = nil
                }
                // On the ground of the first page, not on the grey the system
                // gives one over it.
                .containerBackground(theme.raisedSheet, for: .navigation)
            }
        }
        .sheetTitle("Repositories")
    }

    /// What is chosen of several holds from now on, and nothing that was
    /// chosen while there was one.
    private func choose(_ ticks: StartTicks) {
        fleet.startDraft.ticks = ticks
        fleet.startDraft.place = .main
    }

    /// What keeps a tick as it is.
    private func why(_ one: StartSeveral.One) -> String? {
        switch several.fixed(one) {
        case nil: nil
        case .own: String(localized: "The project’s own")
        case .last: String(localized: "A new branch is made in one repository at least")
        case .never: ChatWords.sentences(one.why)
        }
    }
}

/// The branches of one of several repositories, which its computer is asked
/// for as they are opened.
private struct BranchesOf: View {
    let one: StartSeveral.One
    /// Those that came along with the project's.
    let told: [WorkspaceBase]?
    let choose: (WorkspaceBase) -> Void
    @Environment(Fleet.self) private var fleet
    @State private var read: [WorkspaceBase]?
    @State private var failure: String?
    @State private var asked = 0

    /// They are read again once the computer is reached anew.
    private struct Asking: Equatable {
        let connection: UUID?
        let able: Bool
        let again: Int
    }

    var body: some View {
        let host = StartNow(fleet).computer
        let all = told ?? read
        BranchList(all: all, chosen: one.starts, choose: choose)
            .overlay {
                if all == nil {
                    if let failure {
                        RetryNotice(error: failure) { asked += 1 }
                    } else {
                        ProgressView()
                    }
                }
            }
            .navigationTitle("Other Branch").navigationBarTitleDisplayMode(.inline)
            .barSubtitle(ReviewSource.visible(one.name), sheet: true)
            .task(id: Asking(connection: host?.connectionID, able: host?.canInteract == true, again: asked)) {
                guard all == nil, let host else { return }
                failure = nil
                do {
                    guard host.canInteract, let bridge = host.bridge else { throw BridgeFailure.disconnected }
                    read = try await bridge.bases(of: one.asks).bases
                } catch {
                    if !Task.isCancelled { failure = Refusal(error).words }
                }
            }
    }
}

/// A repository with its tick, which a press on its name turns, and at its
/// end the branch it starts from, which opens all it has.
struct RepositoryTick: View {
    let one: StartSeveral.One
    /// What keeps the tick as it is; nil: a press turns it.
    let why: String?
    let turn, open: () -> Void
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let name = ReviewSource.visible(one.name)
        let lines = size.isAccessibilitySize ? 2 : 1
        TickLayout(words: ChangesRow.words) {
            Button(action: turn) {
                HStack(spacing: 12) {
                    Image(systemName: one.ticked ? "checkmark.circle.fill" : "circle").font(.title3)
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                        .foregroundStyle(one.ticked ? AnyShapeStyle(.primary) : AnyShapeStyle(.tertiary))
                        .opacity(why == nil ? 1 : 0.5)
                        .frame(width: ChangesRow.sign)
                    Text(verbatim: one.short).lineLimit(lines).truncationMode(.middle)
                        .foregroundStyle(one.ticked ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary))
                }
                .padding(.leading, Measure.margin).padding(.vertical, 9)
                .frame(maxWidth: .infinity, minHeight: Measure.target, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(TickStyle()).disabled(why != nil)
            .accessibilityLabel(Text(verbatim: [name, why].compactMap { $0 }.joined(separator: ", ")))
            .accessibilityAddTraits(one.ticked ? .isSelected : [])
            .accessibilityIdentifier("start-repository-" + one.name)
            if let why {
                Text(verbatim: why).font(.footnote).foregroundStyle(Ink.secondary)
                    .padding(.trailing, Measure.margin).padding(.bottom, 9)
                    // It is read with the name.
                    .accessibilityHidden(true)
                    .layoutValue(key: TickLayout.Key.self, value: .why)
            }
            if one.why.isEmpty {
                let from = PlaceWords.start(ReviewSource.visible(one.from))
                Button(action: open) {
                    HStack(spacing: 4) {
                        Text(verbatim: from).font(.subheadline).lineLimit(lines).truncationMode(.middle)
                            .foregroundStyle(one.ticked ? Ink.secondary : Ink.tertiary)
                        WaySign()
                    }
                    .padding(.trailing, Measure.margin).padding(.vertical, 6)
                    .frame(minHeight: Measure.target).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(verbatim: name + ", " + from))
                .accessibilityHint(Text("Shows the branches it can start from"))
                .accessibilityIdentifier("start-from-" + one.name)
                .layoutValue(key: TickLayout.Key.self, value: .from)
            }
        }
    }
}

/// One that cannot be turned is as strong as the others: its tick says it.
private struct TickStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(configuration.isPressed ? 0.5 : 1)
    }
}

/// The tick with its name, under that what keeps it as it is, and the branch
/// at the end of the first line. Where both have no room beside each other
/// the branch stands under the name.
private struct TickLayout: Layout {
    enum Part {
        case tick, why, from
    }

    struct Key: LayoutValueKey { static let defaultValue = Part.tick }

    /// From the row's start to its words.
    let words: CGFloat

    private struct Plan {
        var height: CGFloat = 0
        var parts = [(view: LayoutSubview, at: CGPoint, offer: ProposedViewSize)]()

        /// Puts one there, and tells how high it is.
        mutating func put(_ view: LayoutSubview, at: CGPoint, width: CGFloat) -> CGFloat {
            let offer = ProposedViewSize(width: max(0, width), height: nil)
            parts.append((view, at, offer))
            let high = view.sizeThatFits(offer).height
            height = max(height, at.y + high)
            return high
        }
    }

    private func plan(_ width: CGFloat, _ subviews: Subviews) -> Plan {
        var plan = Plan()
        func part(_ part: Part) -> LayoutSubview? { subviews.first { $0[Key.self] == part } }
        guard let tick = part(.tick) else { return plan }
        let from = part(.from)
        let branch = from?.sizeThatFits(.unspecified) ?? .zero
        let end = branch.width == 0 ? 0 : branch.width + 12
        let beside = tick.sizeThatFits(.unspecified).width + end <= width
        let high = plan.put(tick, at: .zero, width: beside ? width - end : width)
        var under = high
        if let why = part(.why) {
            // It belongs to the name, and stands closer to it than two rows do.
            under -= 9
            under += plan.put(why, at: CGPoint(x: words, y: under), width: width - words)
        }
        if let from {
            // Beside a name written large the branch stands in the same middle.
            _ =
                beside
                ? plan.put(
                    from, at: CGPoint(x: width - branch.width, y: (high - branch.height) / 2), width: branch.width)
                : plan.put(from, at: CGPoint(x: words, y: under), width: width - words)
        }
        return plan
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions().width
        return CGSize(width: width, height: plan(width, subviews).height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for part in plan(bounds.width, subviews).parts {
            part.view.place(at: CGPoint(x: bounds.minX + part.at.x, y: bounds.minY + part.at.y), proposal: part.offer)
        }
    }
}
