import MoonshipBridge
import SwiftUI
import UIKit

/// The list's sizes: on the phone's page, or in the column beside the work
/// (an iPad, an open Duo). Words grow with the person's text size, signs
/// less.
struct ListMetrics {
    /// The person's text size: 1 at the standard one.
    let scale: CGFloat
    /// How wide the list is; 0 before that is known.
    var width: CGFloat = 0
    var signs: CGFloat { min(scale, 1.5) }
    /// The heading of a drawer that is open, and of one that is shut, which is
    /// a row itself.
    var heading: CGFloat { 40 * scale }
    var shut: CGFloat { 44 * scale }
    var tile: CGFloat { 28 * signs }
    var project: CGFloat { 20 * scale }
    /// A name alone, one over a line, and what a second line adds: which
    /// branch it works on, and what is said there.
    var short: CGFloat { 42 * scale }
    var tall: CGFloat { 54 * scale }
    var under: CGFloat { 20 * scale }
    /// The line of the older rows.
    var more: CGFloat { 38 * scale }
    /// One line by a name, a shell's or a session's, as the system's own rows stand.
    var single: CGFloat { 52 * scale }
    var mark: CGFloat { 20 * signs }
    /// What stands at the head of a row and says what it is, and a Helper's.
    var head: CGFloat { 18 * signs }
    var helperHead: CGFloat { 15 * signs }
    /// The sign after a name.
    var small: CGFloat { 15 * signs }
    var name: CGFloat { 17 * scale }
    var line: CGFloat { 15 * scale }
    var age: CGFloat { 12 * scale }
    var sign: CGFloat { 20 * signs }
    var helper: CGFloat { 34 * scale }
    var helperTall: CGFloat { 48 * scale }
    var helperWords: CGFloat { 15 * scale }
    var helperSign: CGFloat { 16 * signs }
    /// Over a project that is open, and under one.
    let between: CGFloat = 14
    /// The column of the projects' tiles, and the room between what is at the
    /// head of a row and its words.
    var column: CGFloat { 30 * signs }
    let gap: CGFloat = 10
    /// Between what stands at the end of a row.
    let apart: CGFloat = 9
    /// From the list's edge to the face of the row in front, and from that
    /// face to the row's signs: together the margin of the search above.
    let outside: CGFloat = 8
    let inside: CGFloat = 8
    /// Where what is at the head of a row begins, by how deep it stands: a
    /// project's tile at 0, and the mark of what belongs to something under the
    /// name of that, so that nobody takes a conversation for a project. In a list
    /// with room for few words it is half so far in: names keep most of it.
    func start(_ deep: Int) -> CGFloat {
        guard deep > 0 else { return outside + inside }
        let far = column + gap + CGFloat(deep - 1) * (head + gap)
        return outside + inside + (width > 0 && width < 270 * scale ? far / 2 : far)
    }
    /// How wide the column is in which that stands, and where the words begin
    /// after it.
    func column(_ deep: Int) -> CGFloat { deep > 0 ? head : column }
    func words(_ deep: Int) -> CGFloat { start(deep) + column(deep) + gap }
    /// So much a computer's name keeps beside a long one of a project, and with
    /// its sign.
    var place: CGFloat { 62 * min(scale, 1.5) + ComputerSign.width(line) + ComputerSign.gap }
    /// With less room than so a branch is not told beside them: cut to a letter
    /// or two it says nothing.
    var branch: CGFloat { 64 * min(scale, 1.5) + line + ComputerSign.gap }
    /// Between a name and a small sign after it.
    let near: CGFloat = 5
}

/// The sign of an agent: its maker's mark, in one ink, the app's spark for any
/// other program, or a branch.
struct ListMark: View {
    /// The program the mark goes by: "claude", "codex", "opencode", "pi" or
    /// "agy"; none for the spark.
    let program: String?
    var branch = false
    let size: CGFloat

    var body: some View {
        Group {
            if branch {
                Image(systemName: "arrow.triangle.branch").font(.system(size: size * 0.8))
            } else if let program, UIImage(named: "agent-" + (program == "agy" ? "antigravity" : program)) != nil {
                Image("agent-" + (program == "agy" ? "antigravity" : program)).renderingMode(.template).resizable()
                    .scaledToFit()
            } else if let program, let first = program.first {
                // An agent the app has no mark of: its first letter.
                Text(verbatim: String(first).uppercased())
                    .font(.system(size: size * 0.8, weight: .semibold, design: .rounded))
            } else {
                Image(systemName: "sparkle").font(.system(size: size * 0.75))
            }
        }
        .frame(width: size, height: size).accessibilityHidden(true)
    }
}

/// Two things on one line, as a name and what is said of it: the first takes
/// the room it needs, and the second keeps what a long one leaves of the row,
/// at most a bit less than half. Their words stand on one baseline.
struct HelperLine: Layout {
    let gap: CGFloat
    /// So much the second has in any case, where that is said, and no more
    /// than three fifths of the row.
    var keeps: CGFloat?

    private func bases(_ subviews: Subviews) -> [CGFloat] {
        subviews.map { $0.dimensions(in: .unspecified)[VerticalAlignment.firstTextBaseline] }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        let wide = sizes.map(\.width).reduce(0, +) + gap * CGFloat(max(0, sizes.count - 1))
        let bases = bases(subviews)
        let under = zip(sizes, bases).map { $0.height - $1 }.max() ?? 0
        return CGSize(width: min(proposal.width ?? wide, wide), height: (bases.max() ?? 0) + under)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard let name = subviews.first else { return }
        let says = subviews.dropFirst().first.map { $0.sizeThatFits(.unspecified).width + gap } ?? 0
        let room = bounds.width
        let kept = keeps.map { min($0 + gap, room * 0.6) } ?? room * 0.45
        let most = ProposedViewSize(width: room - min(says, kept), height: bounds.height)
        // One that is cut leaves the second what it does not fill.
        let width = min(name.sizeThatFits(.unspecified).width, name.sizeThatFits(most).width, most.width ?? room)
        let bases = bases(subviews)
        let base = bounds.minY + (bases.max() ?? 0)
        name.place(
            at: CGPoint(x: bounds.minX, y: base - bases[0]), anchor: .topLeading,
            proposal: ProposedViewSize(width: width, height: bounds.height))
        let x = bounds.minX + width + gap
        subviews.dropFirst().first?.place(
            at: CGPoint(x: x, y: base - bases[1]), anchor: .topLeading,
            proposal: ProposedViewSize(width: max(0, bounds.maxX - x), height: bounds.height))
    }
}

/// The sign of a computer beside its name, crossed out where that one does not
/// answer.
struct ComputerSign: View {
    var crossed = false
    let size: CGFloat

    nonisolated static func width(_ size: CGFloat) -> CGFloat { size * 1.07 }
    /// Between it and the name.
    nonisolated static let gap: CGFloat = 4

    private struct Stroke: Shape {
        func path(in rect: CGRect) -> Path {
            Path { path in
                path.move(to: CGPoint(x: rect.minX + 1, y: rect.minY))
                path.addLine(to: CGPoint(x: rect.maxX - 1, y: rect.maxY))
            }
        }
    }

    var body: some View {
        Image(systemName: "display").font(.system(size: size * 0.86))
            .frame(width: Self.width(size), height: size)
            .overlay {
                if crossed {
                    let thin = max(1, size / 13)
                    // Clear beside the line, so that it is seen over the sign.
                    Stroke().stroke(style: StrokeStyle(lineWidth: 3 * thin, lineCap: .round))
                        .blendMode(.destinationOut)
                    Stroke().stroke(style: StrokeStyle(lineWidth: thin, lineCap: .round))
                }
            }
            .compositingGroup()
            .accessibilityHidden(true)
    }
}

/// The pin after the name of what a person keeps on top: nothing else says why
/// it stands over others that they wrote in later.
struct PinSign: View {
    let size: CGFloat

    var body: some View {
        Image(systemName: "pin").font(.system(size: size * 0.8)).frame(width: size, height: size)
            .foregroundStyle(Ink.tertiary).accessibilityHidden(true)
    }
}

/// The square at the start of a drawer: a project's letters in its colours,
/// or for what is no project the sign of what it is.
struct DrawerTile: View {
    let drawer: ListDrawer
    let size: ListMetrics

    var body: some View {
        switch drawer.kind {
        case .project, .coming: ProjectTile(letters: drawer.letters, hue: drawer.hue, edge: size.tile)
        case .loose, .shells:
            Image(systemName: drawer.kind == .loose ? "display" : "apple.terminal")
                .font(.system(size: size.tile * 0.46, weight: .medium)).foregroundStyle(Ink.secondary)
                .frame(width: size.tile, height: size.tile)
                .background(Ink.bright.opacity(0.1), in: .rect(cornerRadius: size.tile * 0.29))
                .accessibilityHidden(true)
        }
    }
}

/// What a drawer is called: its project, with a pin where that is pinned, and
/// beside it its computer and its branch where either is told. A long name gives
/// way to the computer's, which is cut in its middle, and the branch to both.
struct DrawerName: View {
    let drawer: ListDrawer
    let open: Bool
    let size: ListMetrics
    @Environment(\.dynamicTypeSize) private var type

    private var name: some View {
        HStack(alignment: .firstTextBaseline, spacing: size.near) {
            Text(verbatim: drawer.name)
                .font(.system(size: open ? size.project : size.name, weight: open ? .semibold : .medium))
                .foregroundStyle(open ? Ink.bright : Ink.secondary)
            if drawer.pinned { PinSign(size: size.line) }
        }
    }

    /// The name of its computer, with the sign of one, which alone says of a
    /// computer that is the drawer itself that it does not answer.
    @ViewBuilder private var place: some View {
        if drawer.computer != nil || drawer.kind == .shells && drawer.lost {
            HStack(alignment: .firstTextBaseline, spacing: ComputerSign.gap) {
                ComputerSign(crossed: drawer.lost, size: size.line)
                if let computer = drawer.computer {
                    Text(verbatim: computer).font(.system(size: size.line)).lineLimit(1).truncationMode(.middle)
                }
            }
            .foregroundStyle(Ink.tertiary)
        }
    }

    private func on(_ branch: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: ComputerSign.gap) {
            ListMark(program: nil, branch: true, size: size.line)
            Text(verbatim: branch).font(.system(size: size.line)).lineLimit(1).truncationMode(.middle)
        }
        .foregroundStyle(Ink.tertiary)
    }

    var body: some View {
        if type.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 2) {
                name.lineLimit(2)
                place
                if let branch = drawer.branch { on(branch) }
            }
        } else {
            ViewThatFits(in: .horizontal) {
                if let branch = drawer.branch {
                    HStack(alignment: .firstTextBaseline, spacing: size.gap) {
                        name
                        place
                        on(branch)
                    }
                    .fixedSize()
                    HStack(alignment: .firstTextBaseline, spacing: size.gap) {
                        name.fixedSize()
                        place.fixedSize()
                        on(branch).frame(
                            minWidth: size.branch, idealWidth: size.branch, maxWidth: .infinity, alignment: .leading)
                    }
                }
                HelperLine(gap: size.gap, keeps: size.place) {
                    name.lineLimit(1)
                    place
                }
            }
        }
    }
}

/// How many are in a drawer that is shut.
struct DrawerCount: View {
    let count: Int
    let size: ListMetrics

    var body: some View {
        Text(verbatim: "\(count)").font(.system(size: size.age)).monospacedDigit().foregroundStyle(Ink.secondary)
            .padding(.horizontal, 6).frame(minWidth: 22 * size.signs, minHeight: 20 * size.signs)
            .background(Ink.bright.opacity(0.1), in: .rect(cornerRadius: 10 * size.signs))
    }
}

/// How long ago something was: at the end of its row.
struct ListAge: View {
    let seconds: Int
    let size: ListMetrics

    /// In minutes, in hours, then in days.
    static func words(_ seconds: Int, bundle: Bundle = .main) -> String {
        ConversationAge.words(seconds: seconds, weeks: false, bundle: bundle)
    }
    static func spoken(_ seconds: Int) -> String { ConversationAge.spoken(seconds: seconds, weeks: false) }

    var body: some View { ListEnd(words: Self.words(seconds), size: size) }
}

/// The few words at the end of a row.
struct ListEnd: View {
    let words: String
    let size: ListMetrics

    var body: some View {
        Text(verbatim: words).font(.system(size: size.age)).monospacedDigit().foregroundStyle(Ink.tertiary).fixedSize()
    }
}

/// Behind the row that says how much of a project on its way is there: its
/// computer is asked for as long as that row is in sight.
struct ArrivingWatch: View {
    let project: ComingProject
    let host: Computer

    var body: some View {
        Color.clear.task(id: project.id) { await host.projects.watch(project, on: host) }
    }
}

/// The number of a pull request, in the ink of its checks or of how it ended.
struct PullNumber: View {
    let note: PullNote
    let size: ListMetrics

    var body: some View {
        Text(verbatim: "#\(note.number)").font(.system(size: size.line)).monospacedDigit()
            .foregroundStyle(PullMark.ink(note)).fixedSize().accessibilityHidden(true)
    }
}

/// What stands at the head of a row, under the name of its project, and says
/// what it is.
enum RowHead: Equatable {
    /// A conversation, from the moment it was asked for: the program its agent's
    /// mark goes by, none where the app has no mark for it, and the colour of
    /// its profile where that is not the one new work starts with there.
    case agent(String?, hue: Int?)
    /// A branch of its own, whose conversations stand under it if there are
    /// several, or where none is open.
    case branch
    /// Shells alone, or another program that wants the person.
    case shell
}

/// What a row under a project shows.
struct RowLook {
    var name: String
    var head = RowHead.shell
    /// The person keeps it on top of its project: a pin stands after its name.
    var pinned = false
    /// How much of its name another one's there begins with too.
    var shared = 0
    var state = WorkspaceState.quiet
    /// What is said to the person: a second line.
    var line = ""
    var age: Int?
    /// Its agent's name, as it is said to whom the mark says nothing.
    var maker: String?
    /// The branch it works on in a folder of its own.
    var branch: String?
    var pull: PullNote?
    /// Words stand in its field that were not sent.
    var draft = false
    /// How far in it stands under its project, which is 0.
    var deep = 1
    /// A Helper's, smaller than the agent's it stands under.
    var helper = false
    /// It is what the work beside the list shows.
    var lit = false

    /// That branch in a line under its name, where the name does not say it.
    var on: String? { branch == name ? nil : branch }

    /// What VoiceOver calls it.
    var spoken: String {
        let none = String(localized: "No branch")
        let on = branch.map { its in
            its == name ? String(localized: "Branch") : its == none ? none : String(localized: "on \(its)")
        }
        let kept = pinned ? String(localized: "Pinned") : nil
        return [name, kept, maker == name ? nil : maker, on, pull.map(PullMark.spoken), draft ? String(localized: "Unsent draft") : nil].compactMap { $0 }
            .joined(separator: ", ")
    }

    fileprivate var ink: Color {
        switch state {
        case .waiting, .planNeedsYou: Ink.waitingText
        case .failed: Ink.failedText
        default: Ink.secondary
        }
    }
}

/// Behind the row of what the work beside the list shows, as a sidebar marks the
/// one chosen.
struct LitFace: View {
    let size: ListMetrics
    /// How far in the row stands.
    let deep: Int

    var body: some View {
        RoundedRectangle(cornerRadius: Measure.corner).fill(Color.primary.opacity(0.12))
            .padding(.leading, size.start(deep) - size.inside).padding(.trailing, size.outside)
    }
}

/// A row under a project: at its head what it is, its name, and at its end how
/// it goes or how long ago the person wrote there. Under the name stands which
/// branch it works on, where that is one of its own, and what is said to the
/// person.
struct WorkRow: View {
    let look: RowLook
    let size: ListMetrics
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.colorScheme) private var scheme

    private var named: CGFloat { look.helper ? size.helperWords : size.name }
    private var signed: CGFloat { look.helper ? size.helperSign : size.sign }
    private var start: CGFloat { size.start(look.deep) }

    var body: some View {
        let large = type.isAccessibilitySize
        HStack(alignment: large ? .firstTextBaseline : .center, spacing: size.gap) {
            head
                .frame(width: size.column(look.deep), alignment: .leading)
                // In the middle of the letters of the name's first line.
                .alignmentGuide(.firstTextBaseline) { [named] in $0[VerticalAlignment.center] + named * 0.35 }
            says
        }
        .padding(.leading, start).padding(.trailing, size.outside + size.inside)
        .background { if look.lit { LitFace(size: size, deep: look.deep) } }
        .transformEnvironment(\.wordsGround) { if look.lit { $0 = .chosen } }
    }

    /// At rest it steps back with its name, and is a step stronger with news.
    private var head: some View {
        let mark = look.helper ? size.helperHead : size.head
        let quiet = look.state.rests && !look.lit ? Ink.tertiary : Ink.secondary
        return Group {
            switch look.head {
            case .agent(let program, let hue):
                ListMark(program: program, size: mark)
                    .foregroundStyle(hue.map { ProjectHue.ink($0, dark: scheme == .dark) } ?? quiet)
            case .branch: ListMark(program: nil, branch: true, size: mark).foregroundStyle(quiet)
            case .shell:
                Image(systemName: "apple.terminal").font(.system(size: mark * 0.8)).foregroundStyle(quiet)
                    .frame(width: mark, height: mark).accessibilityHidden(true)
            }
        }
    }

    private var says: some View {
        Group {
            if type.isAccessibilitySize {
                // Words have the whole width there, on two lines.
                VStack(alignment: .leading, spacing: 4) {
                    name.lineLimit(2)
                    if let on = look.on { works(on: on).lineLimit(2) }
                    if !look.line.isEmpty { line.lineLimit(3) }
                    if !look.state.rests || look.age != nil || look.pinned || look.pull != nil || look.draft {
                        HStack(spacing: size.apart) {
                            sign
                            age
                            pin
                            pull
                            draft
                        }
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
            } else {
                VStack(spacing: 2) {
                    HStack(spacing: size.apart) {
                        called
                        draft
                        pull
                        if look.line.isEmpty, tells { age }
                        sign
                    }
                    if let on = look.on {
                        works(on: on).lineLimit(1).truncationMode(.middle)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    if !look.line.isEmpty {
                        HStack(spacing: size.apart) {
                            line.lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
                            age
                        }
                    }
                }
                .frame(minHeight: high)
            }
        }
    }

    private var high: CGFloat {
        switch (look.on != nil, look.line.isEmpty) {
        case (true, false): size.tall + size.under
        case (false, true): look.helper ? size.helper : size.short
        default: look.helper ? size.helperTall : size.tall
        }
    }

    /// The name, which gives way to the pin after it.
    private var called: some View {
        HStack(spacing: size.near) {
            name.lineLimit(1).truncationMode(cut)
            pin
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// Which branch it works on, with that one's sign unless it is the row's own.
    private func works(on branch: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: ComputerSign.gap) {
            if look.head != .branch { ListMark(program: nil, branch: true, size: size.line) }
            Text(verbatim: branch).font(.system(size: size.line))
        }
        .foregroundStyle(Ink.tertiary)
    }

    private var name: some View {
        Text(verbatim: look.name).font(.system(size: named, weight: .medium))
            .foregroundStyle(look.state.rests && !look.lit ? Ink.secondary : Ink.bright)
    }
    private var line: some View {
        Text(verbatim: look.line).font(.system(size: size.line)).foregroundStyle(look.ink)
    }
    @ViewBuilder private var age: some View { if let age = look.age { ListAge(seconds: age, size: size) } }
    @ViewBuilder private var sign: some View {
        if !look.state.rests { StatusGlyph(state: .init(look.state), size: signed) }
    }
    @ViewBuilder private var pin: some View { if look.pinned { PinSign(size: size.small) } }
    @ViewBuilder private var draft: some View {
        if look.draft { Image(systemName: "pencil").font(.system(size: size.line)).foregroundStyle(Ink.secondary) }
    }
    @ViewBuilder private var pull: some View { if let pull = look.pull { PullNumber(note: pull, size: size) } }

    /// The room the name has before all that is after it, but for the age.
    private var room: CGFloat {
        let small = look.pinned ? size.small + size.near : 0
        let ends = (look.state.rests ? 0 : signed + size.apart) + small + (look.draft ? size.line + size.apart : 0)
        let pull = look.pull.map { wide("#\($0.number)", size.line, .regular) + size.apart } ?? 0
        return size.width - size.words(look.deep) - size.outside - size.inside - ends - pull
    }

    private func wide(_ words: String, _ size: CGFloat, _ weight: UIFont.Weight) -> CGFloat {
        (words as NSString).size(withAttributes: [.font: UIFont.systemFont(ofSize: size, weight: weight)]).width
    }

    /// In a narrow list the time of one at work goes before its name is cut to
    /// a few letters.
    private var tells: Bool {
        guard size.width > 0, !look.state.rests, let age = look.age else { return true }
        let words = wide(ListAge.words(age), size.age, .regular) + size.apart
        return room - words >= min(wide(look.name, named, .medium), 6 * named)
    }

    /// How a name is cut where it has no room: in its middle where another
    /// one under the project begins alike for so long that both would be
    /// cut to the same text.
    private var cut: Text.TruncationMode {
        guard look.shared > 0, size.width > 0 else { return .tail }
        return wide(String(look.name.prefix(look.shared)) + "…", named, .medium) >= room ? .middle : .tail
    }
}

extension View {
    /// A row as the list draws it: edge to edge, with no line under it, on
    /// the list's own ground.
    func listLine() -> some View {
        listRowInsets(EdgeInsets()).listRowSeparator(.hidden).listRowBackground(Color.clear)
    }
}
