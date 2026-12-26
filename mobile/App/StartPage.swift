import MoonshipBridge
import SwiftUI

/// A project's page, in the session's own frame: a conversation that has not
/// begun. Its title is the project, a menu of the projects. Over the field
/// stand the two places the work can go to and who does it, each choice in
/// sight; above them the Terminals that are open there and the project's
/// last conversations, to go on with one of those instead. Send starts it;
/// the words stand there as said, and the page goes over into the session.
struct StartPage: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @FocusState private var typing: Bool
    /// What the system keeps free below the page: its own room, or the keyboard.
    @State private var below: CGFloat = 0
    /// How tall the page is, its field, and the choices on that.
    @State private var height = CGFloat.infinity
    @State private var field: CGFloat = 0
    @State private var choices: CGFloat = 0
    /// The computer has kept the page waiting for its projects.
    @State private var slow = false
    /// The files that can be named after "@".
    @State private var named: StartNames.Told?
    @State private var refusal: String?
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure
    @Environment(\.dynamicTypeSize) private var type

    private var draft: StartDraft { fleet.startDraft }
    /// A sheet or a picker stands over the page: the field has the keyboard
    /// again once it closes.
    private var covered: Bool { fleet.panel != nil || fleet.picker.source != nil }
    /// Its own way back: to the session or the place it was opened over.
    private var ownBack: Bool { !fleet.expanded && draft.back != .list }

    var body: some View {
        let now = StartNow(fleet)
        VStack(spacing: 0) {
            StartRoom(now: now) {
                typing = false
            } refused: {
                refusal = $0
            }
            // As wide as the field, and in the middle over it.
            .frame(maxWidth: measure + 2 * Measure.edge).frame(maxWidth: .infinity, maxHeight: .infinity)
            .animation(.snappy(duration: 0.25), value: draft.sent == nil)
            .overlay(alignment: .top) { ChatEdge(edge: .top) }
            .overlay(alignment: .bottom) { ChatEdge(edge: .bottom) }
            foot(now).fixedSize(horizontal: false, vertical: true)
        }
        .frame(minHeight: 0, maxHeight: .infinity)
        .onGeometryChange(for: CGSize.self) {
            CGSize(width: $0.safeAreaInsets.bottom, height: $0.size.height)
        } action: {
            below = $0.width
            height = $0.height
        }
        .background(Color(rgb: theme.background))
        .navigationTitle(Text(verbatim: title(now))).navigationBarTitleDisplayMode(.inline)
        .barSubtitle(subtitle(now))
        .toolbarBackground(.hidden, for: .navigationBar)
        .background {
            // The projects, while one can be chosen.
            if draft.sent == nil, !fleet.workspaceComputers.isEmpty {
                Color.clear.frame(width: 0, height: 0).toolbarTitleMenu { StartProjects(now: now) }
            }
        }
        .modifier(BackAfterFold(own: ownBack))
        .toolbar {
            if ownBack {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Back", systemImage: "chevron.backward") { fleet.backFromNewWork() }
                        .accessibilityIdentifier("new-workspace-back")
                }
            }
        }
        .tint(.primary)
        .alert(
            "The conversation was not resumed",
            isPresented: Binding(get: { refusal != nil }, set: { if !$0 { refusal = nil } })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: refusal ?? "")
        }
        // Others stand in the field: a branch would be chosen for them.
        .onChange(of: draft.id) { fleet.close(.branches) }
        .onChange(of: typing) { _, on in if on || !covered { draft.types(on) } }
        .onChange(of: covered) { _, covered in
            guard !covered else { return draft.acted() }
            draft.awaitsFolder = false
            if draft.typing { draft.askKeyboard() }
        }
        // No keyboard under a sheet, also where the menu that opened it gives
        // the field its keyboard back a moment later. The system takes it as
        // the sheet comes, and gives it back as that goes: to the window's
        // own controller, were it taken from the field any sooner.
        .task(id: typing && covered) {
            guard typing, covered else { return }
            try? await Task.sleep(for: .milliseconds(500))
            if !Task.isCancelled, covered { typing = false }
        }
        // Where there is no project yet, its folder comes first.
        .task(id: draft.asked) { if draft.typing, !covered, !now.known || now.source != nil { typing = true } }
        .modifier(StartReads(now: now, slow: $slow))
        .modifier(StartNames(now: now, asks: typing && draft.sent == nil && draft.mention != nil, told: $named))
    }

    private func title(_ now: StartNow) -> String {
        guard let source = now.source, let computer = now.computer else { return String(localized: "New Work") }
        return computer.projects.projectName(for: source)
    }

    /// What it is, and on which computer where there are several.
    private func subtitle(_ now: StartNow) -> String {
        let place = fleet.computers.count > 1 ? now.computer.map { fleet.computerName($0) } : nil
        let what =
            now.source == nil ? nil : String(localized: "new-work.subtitle", defaultValue: "New work")
        return [what, place].compactMap { $0 }.joined(separator: " · ")
    }

    /// The files that the word being written may mean, and what there is to
    /// say where none are offered: that they are on their way, or did not come.
    private func offered(_ now: StartNow) -> (rows: [FieldSuggestions.Row], note: FieldSuggestions.Note?) {
        guard typing, draft.sent == nil, let mention = draft.mention, let computer = now.computer, computer.online,
            let named, named.computer == computer.id, named.of == now.files
        else { return ([], nil) }
        return ((named.files?.named(mention) ?? []).map { .init(name: $0, isFile: true) }, named.note)
    }

    private func foot(_ now: StartNow) -> some View {
        let claim = now.claim(slow: slow)
        let (files, note) = offered(now)
        let offers = !files.isEmpty || note != nil
        let bottom = Measure.foot(below: below, column: fleet.sideBar)
        let low = height < 400
        let top: CGFloat = low ? 2 : 6
        // What the field leaves over it: for the choices, and for what is
        // said over them, which comes first where the keyboard leaves too
        // little for both. The choices are back once it is down.
        let room = height - top - bottom - field
        let said = claim == nil ? 0 : Measure.line * (type.isAccessibilitySize ? 3 : 1.5) + Measure.gap
        return VStack(alignment: .leading, spacing: 0) {
            if offers {
                // In the room of what else stands over the field.
                FieldSuggestions(
                    rows: files, note: note, most: max(room - Measure.gap, Measure.line), close: { draft.shutMention() }
                ) {
                    draft.write(draft.words.completed(with: "@" + $0.name), for: draft.id)
                }
                .padding(.bottom, Measure.gap)
            } else if let claim {
                AtMost(height: max(Measure.line, room - choices - Measure.gap)) {
                    StartNotice(claim: claim, now: now)
                }
                .clipShape(.rect(cornerRadius: Measure.corner))
                // Puts the keyboard down: it may be all there is over that.
                .onTapGesture { typing = false }
                .padding(.bottom, Measure.gap)
            }
            if draft.sent == nil, !offers {
                let left = max(room - said, 0)
                AtMost(height: left) { StartChoose(gap: low ? Measure.gap : 12, room: left) }
                    .onGeometryChange(for: CGFloat.self) {
                        $0.size.height
                    } action: {
                        choices = $0
                    }
            }
            StartField(typing: $typing, low: low)
                .onGeometryChange(for: CGFloat.self) {
                    $0.size.height
                } action: {
                    field = $0
                }
        }
        .frame(maxWidth: measure)
        .padding(.horizontal, Measure.edge).padding(.top, top).padding(.bottom, bottom)
        .animation(.snappy(duration: 0.25), value: claim)
        .animation(.snappy(duration: 0.25), value: offers)
        .animation(.snappy(duration: 0.25), value: choices == 0)
    }
}

/// The page on a wide screen: in the work's card, as wide as the window
/// leaves it.
struct WideStart: View {
    var fold: CGFloat = 0
    @Environment(\.theme) private var theme

    var body: some View {
        StartPage()
            .clipShape(.rect(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(Ink.edge.opacity(0.6)) }
            .padding(.leading, 8 + fold).padding(.trailing, 8).padding(.vertical, 8)
            .background(theme.backdrop)
    }
}

// MARK: What it reads

/// What the page asks the computer for while it is seen: its projects where
/// they have not come, the project's branches and what its folder holds, the
/// conversations, and what the agent's plan and models are.
private struct StartReads: ViewModifier {
    let now: StartNow
    @Binding var slow: Bool
    @Environment(Fleet.self) private var fleet

    /// The computer as it can be asked now.
    private struct Asking: Equatable {
        let computer: UUID?
        let connection: UUID?
        let able: Bool
        var of: Data?
        @MainActor init(_ now: StartNow, of: Data? = nil) {
            computer = now.computer?.id
            connection = now.computer?.connectionID
            able = now.computer?.canInteract == true && now.known
            self.of = of
        }
    }

    /// They are read again as the project gets another repository.
    private struct Branching: Equatable {
        let asking: Asking
        let repositories: [Data]
    }

    /// Its folder is counted again once nobody is at work in it any more.
    private struct Counting: Equatable {
        let asking: Asking
        let busy: Bool
    }

    /// What the page shows its words for.
    private struct Shown: Equatable {
        let computer: UUID?
        let source: ProjectID?
        let known, sent, held: Bool
        let agent: String
        let last: StartDraft.Found
        @MainActor init(_ now: StartNow, _ draft: StartDraft) {
            computer = now.computer?.id
            source = now.source?.id
            known = now.known
            sent = draft.sent != nil
            held = draft.found != nil
            agent = now.agent
            last = now.last
        }
    }

    func body(content: Content) -> some View {
        content
            .onChange(of: Shown(now, fleet.startDraft), initial: true) {
                fleet.startDraft.hold(now)
            }
            .task(id: now.waits) {
                slow = false
                guard now.waits, let computer = now.computer else { return }
                computer.projects.readIfAwaited(on: computer)
                try? await Task.sleep(for: .milliseconds(600))
                if !Task.isCancelled { slow = true }
            }
            .task(id: Branching(asking: Asking(now, of: now.source?.id.key), repositories: now.repositories)) {
                await readBranches()
            }
            .task(id: Asking(now, of: now.git ? started : now.source?.id.key)) { await readSettings() }
            .task(id: Counting(asking: Asking(now, of: started), busy: now.busy)) { await countChanges() }
            .task(id: Asking(now)) {
                guard now.known, let computer = now.computer else { return }
                if computer.resumes { computer.conversations.freshen(on: computer) }
                if computer.agentProfiles != nil { await computer.readPlans() }
            }
            .task(id: Asking(now, of: Data(now.program.utf8))) {
                guard now.profile != nil, let computer = now.computer, computer.canInteract else { return }
                await computer.readModels(now.program)
            }
    }

    /// The project, once it is known to have branches to start from.
    private var started: Data? { now.git ? now.branches?.source : nil }

    /// The branches read before stand meanwhile, so that nothing moves.
    private func readBranches() async {
        guard now.known, !now.gone, let computer = now.computer, computer.canInteract, let bridge = computer.bridge,
            let source = now.source, source.holdsGit
        else { return }
        var read = StartDraft.Branches(computer: computer.id, root: source.root, source: source.id.key, bases: [])
        do {
            if now.repositories.isEmpty {
                read.bases = try await bridge.workspaces(in: source, named: !computer.projects.older).bases
            } else {
                read = .init(source, on: computer.id, try await bridge.bases(of: source.id))
            }
        } catch WorkspaceIssue.noHistory {
            // In Git, without a commit yet: there is no branch to start from.
        } catch { return }
        guard !Task.isCancelled else { return }
        let draft = fleet.startDraft
        let before = draft.branches.flatMap { $0.computer == computer.id && $0.root == source.root ? $0 : nil }
        read.changed = read.changed ?? before?.changed
        read.naming = before?.naming
        draft.branches = read
    }

    /// How the computer names a new branch after what is written, and whose
    /// commands go without the project's variables.
    private func readSettings() async {
        let branches = started != nil
        guard branches || !now.git, let computer = now.computer, computer.canInteract, let source = now.source else {
            return
        }
        let answer = await computer.projectAnswer(["settings", source.root])
        guard !Task.isCancelled else { return }
        let draft = fleet.startDraft
        switch answer {
        case .success(let settings):
            if branches { draft.branches?.naming = BranchNaming(settings: settings) }
            draft.withheld = .init(
                computer: computer.id, root: source.root, from: settings["withheldFrom"]?.strings ?? [])
        // A computer of before these settings names every branch alike.
        case .failure(let refusal): if branches, !refusal.unanswered { draft.branches?.naming = .usual }
        }
    }

    /// How many files of the project's own folder are not committed, which a
    /// large one takes a moment to tell: the last number stands meanwhile.
    private func countChanges() async {
        guard !now.busy, started != nil, let computer = now.computer, computer.canInteract,
            computer.projects.catalog?.lastStart?.place != nil, let home = now.home,
            case .success(let answer) = await computer.projectAnswer(["bases", home.id.word]), !Task.isCancelled
        else { return }
        fleet.startDraft.branches?.changed = answer["changed"]?.int
    }
}

// MARK: Above the field

/// The room over the field: what is open in the project, and its last
/// conversations; what was said, once it is sent; else who will answer, or
/// what is missing.
private struct StartRoom: View {
    let now: StartNow
    /// Puts the keyboard away.
    let rest: () -> Void
    let refused: (String) -> Void
    @Environment(Fleet.self) private var fleet
    @State private var pressed: String?
    @State private var width: CGFloat = 0

    /// The project's last conversations that rest: one open in a tab stands
    /// in the list of the workspaces.
    private var recent: [Conversation] {
        guard let computer = now.computer, computer.resumes, let root = now.source?.root else { return [] }
        return ResumeRows.resting(computer.conversations.rows ?? [], in: root, places: ConversationPlaces(computer))
    }

    /// Whether the conversations are still on their way: nothing stands in
    /// their place then, to go again as they come.
    private var reading: Bool {
        guard let computer = now.computer, computer.resumes else { return now.waits }
        return computer.conversations.rows == nil && computer.conversations.failure == nil
    }

    var body: some View {
        Group {
            if let sent = fleet.startDraft.sent {
                StartSaid(order: sent.order, width: width)
            } else if now.source == nil {
                nothing
            } else {
                let open = now.open
                let recent = recent
                if open.isEmpty, recent.isEmpty {
                    StartBeginning(now: now).opacity(reading ? 0 : 1)
                        .contentShape(.rect).onTapGesture(perform: rest)
                } else {
                    list(open, recent)
                }
            }
        }
        .onGeometryChange(for: CGFloat.self) {
            $0.size.width
        } action: {
            width = $0
        }
    }

    /// What is open comes first: where the keyboard takes the room, the older
    /// conversations are the first to go under the card.
    private func list(_ open: [ListComputer.Plain], _ talks: [Conversation]) -> some View {
        // Lower than a title and a line it would show a slice of words.
        AllOrNothing(least: 64) { rows(open, talks) }
            .background { Color.clear.contentShape(.rect).onTapGesture(perform: rest) }
    }

    private func rows(_ open: [ListComputer.Plain], _ talks: [Conversation]) -> some View {
        List {
            Group {
                if !open.isEmpty {
                    title(Text(String(localized: "conversation.open", defaultValue: "Open")), first: true)
                    ForEach(open) { row($0) }.modifier(RoomRow())
                }
                if !talks.isEmpty {
                    title(Text("Resume"), first: open.isEmpty)
                    ForEach(talks, id: \.key) { row($0) }.modifier(RoomRow())
                }
            }
            .listRowBackground(Color.clear)
        }
        .listStyle(.plain).clearTop().scrollContentBackground(.hidden)
        .environment(\.defaultMinListRowHeight, 1)
        .scrollDismissesKeyboard(.interactively)
        .gesture(TapBesideRows(action: rest))
    }

    private func title(_ words: Text, first: Bool) -> some View {
        TitleRow(words, first: first, close: fleet.sideBar).dynamicTypeSize(...DynamicTypeSize.accessibility2)
            .contentShape(.rect).onTapGesture(perform: rest)
    }

    /// A Terminal that has no row in the list of the workspaces.
    private func row(_ open: ListComputer.Plain) -> some View {
        Button {
            guard let computer = now.computer else { return }
            rest()
            fleet.select(computer, open.id)
        } label: {
            OpenRow(open: open)
        }
        .accessibilityHint(Text("Goes to this Terminal"))
        .accessibilityIdentifier("new-workspace-open-\(open.id)")
    }

    private func row(_ talk: Conversation) -> some View {
        let computer = now.computer
        let opening = computer?.workspaceOpening != nil
        let press = { (chat: Bool?) in
            guard let computer, computer.workspaceOpening == nil else { return }
            rest()
            pressed = talk.key
            fleet.resumeFromNewWork(talk, on: computer, chat: chat, refused: refused)
        }
        return Button {
            press(nil)
        } label: {
            ConversationRow(talk: talk, opening: opening && pressed == talk.key)
        }
        .allowsHitTesting(!opening)
        .modifier(ResumeInTerminal(talk: talk) { press(false) })
        .accessibilityHint(Text("Goes on with this conversation"))
        .accessibilityIdentifier("new-workspace-resume")
    }

    /// No project to start in: the computer has none, or tells none yet.
    @ViewBuilder private var nothing: some View {
        if let computer = now.computer, now.known {
            ContentUnavailableView {
                Label("No project yet", systemImage: "folder")
            } description: {
                Text("Open a folder on \(fleet.computerName(computer)) to work in.").foregroundStyle(Ink.secondary)
            } actions: {
                Button("Open Folder…") { fleet.openFolder(on: computer) }.mainWay()
                    .disabled(!computer.canInteract)
                    .accessibilityIdentifier("new-workspace-open-folder")
            }
        } else {
            Color.clear.contentShape(.rect).onTapGesture(perform: rest)
        }
    }
}

private struct RoomRow: ViewModifier {
    func body(content: Content) -> some View {
        content.frame(minHeight: 34)
            .listRowInsets(.init(top: 6, leading: Measure.margin, bottom: 6, trailing: Measure.margin))
            .listRowSeparator(.hidden)
    }
}

/// A Terminal that is open, as the conversations under it have their rows.
private struct OpenRow: View {
    let open: ListComputer.Plain
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1

    var body: some View {
        let tall = type.isAccessibilitySize
        HStack(alignment: tall ? .firstTextBaseline : .center, spacing: 12) {
            Image(systemName: "apple.terminal").font(.system(size: 16 * min(scale, 1.6))).foregroundStyle(Ink.secondary)
                .frame(width: 24 * min(scale, 1.6)).accessibilityHidden(true)
            Text(verbatim: open.name).lineLimit(tall ? 3 : 1).truncationMode(.middle)
            Spacer(minLength: 6)
            if open.ended {
                Text("Ended").font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(1).fixedSize()
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

/// All the room there is for what it holds, or none where that is lower than
/// `least`: nothing of it is there then, to be seen, pressed or read.
private struct AllOrNothing: Layout {
    let least: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        proposal.replacingUnspecifiedDimensions()
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let height = bounds.height < least ? 0 : bounds.height
        subviews.first?.place(at: bounds.origin, proposal: ProposedViewSize(width: bounds.width, height: height))
    }
}

/// A tap on a list beside its rows. SwiftUI's own, on the whole list, takes
/// the press from the rows.
private struct TapBesideRows: UIGestureRecognizerRepresentable {
    let action: () -> Void

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            !sequence(first: touch.view, next: { $0?.superview }).prefix { $0 != nil }
                .contains { $0 is UICollectionViewCell }
        }
    }

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Coordinator { Coordinator() }

    func makeUIGestureRecognizer(context: Context) -> UITapGestureRecognizer {
        let tap = UITapGestureRecognizer()
        tap.cancelsTouchesInView = false
        tap.delegate = context.coordinator
        return tap
    }

    func handleUIGestureRecognizerAction(_ tap: UITapGestureRecognizer, context: Context) {
        if tap.state == .ended { action() }
    }
}

/// What a person said with Send, as the conversation will show it and where
/// it will stand there, at the foot; and what went with it.
private struct StartSaid: View {
    let order: StartOrder
    /// The room's, by which a bubble is as wide as in the conversation.
    let width: CGFloat

    var body: some View {
        // At the foot, and with it as the keyboard goes down.
        ViewThatFits(in: .vertical) {
            words.frame(maxHeight: .infinity, alignment: .bottom)
            ScrollView { words }.defaultScrollAnchor(.bottom)
        }
    }

    private var words: some View {
        VStack(alignment: .trailing, spacing: 8) {
            ForEach(order.files) { file in
                Label(file.name, systemImage: FieldFiles.symbol(file.name)).font(.footnote)
                    .foregroundStyle(Ink.secondary).lineLimit(1)
            }
            // Where they are not the workspace's name.
            if order.asks, !order.words.isEmpty {
                Text(verbatim: order.words).chatFont(size: ChatType.text).lineSpacing(ChatType.leading)
                    .padding(.horizontal, 14).padding(.vertical, 10)
                    .background(Plane.field, in: .rect(cornerRadius: 18))
                    .frame(maxWidth: ChatBubble.widest(in: width), alignment: .trailing)
                    .accessibilityLabel(Text("You said, \(order.words)"))
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .padding(.horizontal, Measure.edge)
        // The list's own room, and that of a row of it.
        .padding(.top, ChatListLayout.top + 18).padding(.bottom, ChatListLayout.bottom + 8)
    }
}

/// Before the first conversation of a project: who will answer, in the
/// middle of the room, as a chat nothing was said in shows it; as much of
/// it as fits.
private struct StartBeginning: View {
    let now: StartNow
    @Environment(Fleet.self) private var fleet

    var body: some View {
        ViewThatFits(in: .vertical) {
            VStack(spacing: 14) {
                AgentTile(agent: now.agent.isEmpty ? nil : now.program, size: 52)
                words
            }
            VStack(spacing: 14) { words }
            Color.clear
        }
        .padding(.horizontal, Measure.edge * 2)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .opacity(now.known ? 1 : 0)
    }

    @ViewBuilder private var words: some View {
        said.accessibilityElement(children: .combine).accessibilityIdentifier("new-workspace-beginning")
        if now.known, let computer = now.computer, computer.hasAgents, !now.tasks { UpdateWay(host: computer) }
    }

    private var said: some View {
        VStack(spacing: 4) {
            Text(verbatim: now.agent.isEmpty ? String(localized: "Terminal") : now.title)
                .font(.title3.weight(.semibold)).lineLimit(2)
            if let model = now.model {
                Text(verbatim: model).font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(1)
            }
            if now.known, let computer = now.computer {
                Group {
                    if !computer.hasAgents {
                        Text("No agent is installed on \(fleet.computerName(computer)).")
                    } else if !now.tasks {
                        // A computer of before the first message: what is written names the workspace.
                        Text("Update Moonship on \(fleet.computerName(computer)) to start its agents with a task.")
                    }
                }
                .font(.subheadline).foregroundStyle(Ink.secondary)
                .fixedSize(horizontal: false, vertical: true)
            }
        }
        .multilineTextAlignment(.center)
    }
}

// MARK: The plane

/// What the one plane over the field says.
enum StartClaim: Equatable {
    /// The computer cannot be reached.
    case net
    /// It is sent, and on its way.
    case sent
    /// The computer has not told its projects yet.
    case waits
    /// It could not tell them.
    case unread(String)
    /// Its Moonship is too old for that: it has to be updated first.
    case older(String)
    /// The last try did not start.
    case failed(String)
    /// It cannot go as it is written.
    case stays(String)
    /// Files chosen for it are not on this device any more.
    case missing(String)
    /// The agent's plan is used up.
    case spent(String)
    /// The agent's commands go without the project's variables.
    case withheld
    /// The agent is signed out there.
    case out(String)

    /// It stands with a way on.
    var leadsOn: Bool {
        switch self {
        case .net, .unread, .older: true
        default: false
        }
    }
}

extension StartNow {
    /// The highest claim on the plane; nil where nothing is to be said.
    func claim(slow: Bool) -> StartClaim? {
        let draft = fleet.startDraft
        guard let computer, computer.online else { return .net }
        if draft.sent != nil { return .sent }
        if !known {
            if let failure = computer.projects.failure {
                return computer.projects.older ? .older(failure) : .unread(failure)
            }
            return slow ? .waits : nil
        }
        if let problem = draft.problem { return .failed(problem) }
        if let stays { return outdated ? .older(stays) : .stays(stays) }
        if !draft.missing.isEmpty { return .missing(KeptFile.gone(draft.missing)) }
        if let profile, let plan = computer.plans[profile.id] {
            if plan.problem == .signedOut {
                // In a Terminal the agent asks for the sign-in itself.
                if chat { return PlanProblem.sentence(plan, agent: profile.agent).map { .out($0) } }
            } else if let words = spent(profile, plan, on: computer) {
                return .spent(words)
            }
        }
        return withheld ? .withheld : nil
    }

    /// "Claude Code’s plan is used up until 14:30", and who starts in its place.
    private func spent(_ profile: AgentProfile, _ plan: PlanReading, on computer: Computer) -> String? {
        let clock = computer.clockNow
        guard let until = plan.usedUp(now: clock) else { return nil }
        let other = standIn?.profile
        let name = other.map { ProfileWords.name(profile, beside: $0) } ?? profile.title
        let when = until.map { ProfileWords.when($0, now: clock) }
        switch (when, other.map { ProfileWords.name($0, beside: profile) }) {
        case (let when?, let other?):
            return String(localized: "\(name)’s plan is used up until \(when). \(other) starts instead.")
        case (let when?, nil): return String(localized: "\(name)’s plan is used up until \(when).")
        case (nil, let other?): return String(localized: "\(name)’s plan is used up. \(other) starts instead.")
        case (nil, nil): return String(localized: "\(name)’s plan is used up.")
        }
    }

    /// What its plan leaves, where that is to be known before a start: in
    /// words, and in short where there is no room for them.
    var left: (words: String, short: String?)? {
        guard let computer, let profile, let plan = computer.plans[profile.id] else { return nil }
        if plan.problem == .signedOut { return (String(localized: "Not signed in"), nil) }
        if plan.usedUp(now: computer.clockNow) != nil { return (String(localized: "used up"), nil) }
        guard let window = plan.shown, window.used < 100, PlanWords.ink(window) == .waiting else { return nil }
        return (String(localized: "\(window.left)% left"), String(localized: "\(window.left)%"))
    }

    /// The model it starts with, and the effort, where they are named.
    var model: String? {
        guard profile != nil, !choice.id.isEmpty || !choice.effort.isEmpty else { return nil }
        let name =
            choice.id.isEmpty ? nil : computer?.modelLists[program]?.first { $0.id == choice.id }?.title ?? choice.id
        let effort = choice.effort.isEmpty ? nil : EffortWords.name(choice.effort)
        return [name, effort].compactMap { $0 }.joined(separator: " · ")
    }
}

/// What is said over the field, in the room that is there. Longer than that
/// it scrolls, with the field in sight under it. What has a way on is first
/// written smaller, as small as it takes: in the largest type its button
/// stands under the words, and out of sight nobody would look for it.
private struct StartNotice: View {
    let claim: StartClaim
    let now: StartNow
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        if type.isAccessibilitySize, claim.leadsOn {
            ViewThatFits(in: .vertical) {
                plane
                ForEach([DynamicTypeSize.accessibility2, .accessibility1, .xxxLarge, .large], id: \.self) { size in
                    plane.dynamicTypeSize(...size)
                }
                scrolled.dynamicTypeSize(...DynamicTypeSize.large)
            }
        } else {
            scrolled
        }
    }

    private var plane: some View { StartPlane(claim: claim, now: now) }
    private var scrolled: some View {
        ScrollView { plane }.scrollBounceBehavior(.basedOnSize).scrollIndicatorsFlash(onAppear: true)
    }
}

private struct StartPlane: View {
    let claim: StartClaim
    let now: StartNow
    @Environment(Fleet.self) private var fleet

    var body: some View {
        switch claim {
        case .net: net
        case .sent: started
        case .waits: NetLine(.dialing, text: Text("Waiting for the computer"))
        case .unread(let why):
            NetLine(
                .failed, text: Text(verbatim: ChatWords.sentences(why)), actionTitle: Text("Try Again"),
                actionID: "new-workspace-read"
            ) {
                if let computer = now.computer { computer.projects.retry(on: computer) }
            }
        case .older(let why):
            NetLine(
                .needsYou, text: Text(verbatim: ChatWords.sentences(why)), actionTitle: Text("Update…"),
                actionID: "open-updates"
            ) {
                fleet.openUpdates(of: now.computer)
            }
        case .failed(let why):
            NetLine(.failed, text: Text(verbatim: ChatWords.sentences(why)))
                .accessibilityIdentifier("new-workspace-problem")
        case .stays(let why), .missing(let why), .out(let why): NetLine(.needsYou, text: Text(verbatim: why))
        case .spent(let why): NetLine(.limited, text: Text(verbatim: why))
        case .withheld:
            NetLine(
                .terminal,
                text: Text(
                    "Codex’s commands in a Terminal go without this project’s variables. In a chat they have them."))
        }
    }

    /// How long it has been on its way, once that is worth a word.
    @ViewBuilder private var started: some View {
        if let start = fleet.startDraft.sent {
            TimelineView(.periodic(from: start.began, by: 1)) { tick in
                let since = Int(tick.date.timeIntervalSince(start.began))
                StepLine(
                    step: Text("Starting"),
                    detail: since < 3 ? nil : ChatTime.duration(since * 1000).map { Text(verbatim: $0) })
            }
            .accessibilityIdentifier("new-workspace-starting")
        }
    }

    /// The computer can't be reached: what is written waits here.
    @ViewBuilder private var net: some View {
        if let computer = now.computer {
            ComputerLine(host: computer, id: "new-workspace-connect", stays: true)
        }
    }
}

// MARK: The choices

/// What the choices over the field say. Nothing is guessed: until the
/// computer has told what it has, they say what they last said of it, or
/// are not there.
struct StartChoices: Equatable {
    let computer: UUID
    /// Where the work can go.
    let places: [StartHalf]
    /// The agent and its account; "Terminal Only".
    let agent: String
    /// The agent's program, for its mark; nil for a Terminal only.
    let program: String?
    /// There are agents to choose from.
    let agents: Bool
    /// The model where it is not the profile's own.
    let model: String?
    /// What its plan leaves, where that is little.
    let left, short: String?
    /// It starts as a chat; nil where the agent can be none.
    let chat: Bool?

    @MainActor init?(_ now: StartNow) {
        guard now.known, let computer = now.computer, now.source != nil else { return nil }
        self.computer = computer.id
        places = now.halves
        agent = now.agent.isEmpty ? String(localized: "Terminal Only") : now.title
        program = now.agent.isEmpty ? nil : now.program
        agents = computer.hasAgents
        model = now.choice == now.own ? nil : now.model ?? String(localized: "Default")
        (left, short) = (now.left?.words, now.left?.short)
        chat = now.canChat ? now.chat : nil
    }
}

/// Where the work goes and who does it, each a press away from the field:
/// the places on their card, and under it the agent, as a chat or in its
/// Terminal. Where the room is low the sentences give way, line by line,
/// and the choices last, all of them at once: none is ever cut.
private struct StartChoose: View {
    /// Between the two, and to the field under them.
    let gap: CGFloat
    /// How tall they can be.
    let room: CGFloat
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let now = StartNow(fleet)
        let told = StartChoices(now)
        let kept = fleet.startDraft.choices.flatMap { $0.computer == now.computer?.id && !now.known ? $0 : nil }
        let said = told ?? kept
        Group {
            if said != nil || !now.known {
                // As tall while they are awaited: nothing moves when they come.
                let places = said?.places ?? StartHalf.usual
                ViewThatFits(in: .vertical) {
                    ChooseLayout(gap: gap, room: room) {
                        ViewThatFits(in: .vertical) {
                            ForEach(StartPlaces.Form.all(in: type), id: \.self) {
                                StartPlaces(places: places, form: $0)
                            }
                        }
                        StartChips(choices: said, now: now)
                    }
                    Color.clear.frame(height: 0).accessibilityHidden(true)
                }
                .opacity(said == nil ? 0 : 1).accessibilityHidden(said == nil)
            }
        }
        // The words over them have the room at the largest sizes.
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
        .disabled(told == nil)
        .onChange(of: told, initial: true) { _, told in if let told { fleet.startDraft.choices = told } }
    }
}

/// The places, and under them who does it, saying as much as there is room
/// for. Where even the least of that is too tall a phone on its side has the
/// width for both on one line.
///
/// Each stays the view it is all the while. The keyboard gets lower as the
/// agents’ menu opens, there is room for more, and the button the menu is
/// coming out of must still be there: the system ends the app otherwise.
private struct ChooseLayout: Layout {
    /// Between the two, and to the field under them.
    let gap: CGFloat
    /// How tall both can be. They are taller where that is too little for
    /// the least they say: whoever holds them has to look.
    let room: CGFloat
    /// To the field, where they stand beside each other.
    private static let under: CGFloat = 4
    /// The width each needs there. A phone on its side has it, also in small
    /// type, where the page is narrower; on an upright one they would be cut.
    private static let least: CGFloat = 240

    /// Where each of them goes, and what it is offered there.
    private struct Plan {
        let height: CGFloat
        let places, agent: (at: CGPoint, offer: ProposedViewSize)
    }

    private func plan(_ width: CGFloat, _ subviews: Subviews) -> Plan {
        let (places, agent) = (subviews[0], subviews[1])
        let foot = ProposedViewSize(width: width, height: nil)
        let low = agent.sizeThatFits(foot).height
        let left = room - low - 2 * gap
        let head = ProposedViewSize(width: width, height: max(left, 0))
        let high = places.sizeThatFits(head).height
        let half = (width - Measure.gap) / 2
        if high <= left || half < Self.least {
            return Plan(
                height: high + low + 2 * gap, places: (.zero, head), agent: (CGPoint(x: 0, y: high + gap), foot))
        }
        // Offered no height the places say their names alone.
        let (names, beside) = (ProposedViewSize(width: half, height: 0), ProposedViewSize(width: half, height: nil))
        let (one, other) = (places.sizeThatFits(names).height, agent.sizeThatFits(beside).height)
        let line = max(one, other)
        return Plan(
            height: line + Self.under, places: (CGPoint(x: 0, y: (line - one) / 2), names),
            agent: (CGPoint(x: half + Measure.gap, y: (line - other) / 2), beside))
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions().width
        return CGSize(width: width, height: plan(width, subviews).height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let plan = plan(bounds.width, subviews)
        for (view, to) in zip(subviews, [plan.places, plan.agent]) {
            view.place(at: CGPoint(x: bounds.minX + to.at.x, y: bounds.minY + to.at.y), proposal: to.offer)
        }
    }
}

/// Who does it, and whether as a chat or in its Terminal.
private struct StartChips: View {
    let choices: StartChoices?
    let now: StartNow
    @Environment(Fleet.self) private var fleet

    var body: some View {
        HStack(spacing: 6) {
            if let choices {
                agent(choices)
                if let chat = choices.chat { StartFormSwitch(chat: chat, close: choices.left != nil) }
            }
        }
        .frame(maxWidth: .infinity, minHeight: Measure.target, alignment: .leading)
        // A finger's height for each, partly in the room around them.
        .padding(.vertical, -ChipMeasure.reach)
        // Larger than this the two would not stand on one line.
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
    }

    @ViewBuilder private func agent(_ choices: StartChoices) -> some View {
        let words = [choices.agent, choices.model, choices.left].compactMap { $0 }.joined(separator: ", ")
        if choices.agents {
            Menu {
                StartAgents(now: now)
            } label: {
                face(choices)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Agent"))
            .accessibilityValue(Text(verbatim: words))
            .accessibilityIdentifier("new-workspace-agent")
        } else {
            // No agent on the computer: there is only its Terminal.
            face(choices).accessibilityElement(children: .combine).accessibilityIdentifier("new-workspace-agent")
        }
    }

    /// As much of it as has the room; the agent's name always.
    private func face(_ choices: StartChoices) -> some View {
        ViewThatFits(in: .horizontal) {
            if choices.model != nil { chip(choices, model: choices.model, left: choices.left) }
            if choices.left != nil { chip(choices, left: choices.left) }
            if choices.short != nil { chip(choices, left: choices.short) }
            chip(choices)
        }
    }

    private func chip(_ choices: StartChoices, model: String? = nil, left: String? = nil) -> some View {
        FieldChip(words: choices.agent, more: model, left: left, menu: choices.agents) {
            if let program = choices.program {
                ListMark(program: program, size: 15)
            } else {
                Image(systemName: "apple.terminal").font(.footnote)
            }
        }
    }
}

/// The two ways an agent starts, both in sight: as a chat, or in its Terminal.
private struct StartFormSwitch: View {
    let chat: Bool
    /// The words stand closer: what the plan leaves is said beside them.
    let close: Bool
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 0) {
            part(Text("Chat"), chosen: chat) { fleet.startDraft.chat = true }
            part(Text("Terminal"), chosen: !chat) { fleet.startDraft.chat = false }
        }
        .padding(.horizontal, 2)
        .background(Capsule().fill(Plane.field).padding(.vertical, ChipMeasure.reach))
        .fixedSize()
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Form"))
        .accessibilityIdentifier("new-workspace-form")
    }

    private func part(_ words: Text, chosen: Bool, choose: @escaping () -> Void) -> some View {
        Button(action: choose) {
            words.font(.subheadline.weight(.medium)).lineLimit(1)
                .foregroundStyle(chosen ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary))
                .padding(.horizontal, close ? 7 : 11).frame(minHeight: ChipMeasure.height - 4)
                .background { if chosen { Capsule().fill(theme.isDark ? .primary.opacity(0.14) : Color.white) } }
                .padding(.vertical, 2 + ChipMeasure.reach).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}

private enum ChipMeasure {
    static let height: CGFloat = 34
    /// How far a press on it reaches over and under it.
    static let reach = (Measure.target - height) / 2
}

/// One choice over a field, in a capsule: its sign, what is chosen, and the
/// arrow of its menu.
private struct FieldChip<Sign: View>: View {
    let words: String
    var more: String?
    /// What stands in amber behind it.
    var left: String?
    var menu = true
    @ViewBuilder let sign: Sign

    var body: some View {
        HStack(spacing: 5) {
            sign.accessibilityHidden(true)
            // Cut in the middle, where two accounts of one agent are alike.
            Text(verbatim: words).truncationMode(.middle).minimumScaleFactor(0.7)
            Group {
                if let more { Text(verbatim: more).foregroundStyle(Ink.secondary) }
                if let left { Text(verbatim: left).foregroundStyle(Ink.waitingText) }
            }
            .font(.footnote.weight(.medium))
            if menu {
                Image(systemName: "chevron.down").font(.caption2.weight(.bold)).imageScale(.small)
                    .foregroundStyle(.secondary).accessibilityHidden(true)
            }
        }
        .font(.subheadline.weight(.medium)).lineLimit(1)
        .padding(.horizontal, 11).frame(minHeight: ChipMeasure.height)
        .background(Plane.field, in: .capsule)
        .padding(.vertical, ChipMeasure.reach).contentShape(.rect)
    }
}

/// The agents of the computer, one start of each account with what its plan
/// leaves, and a Terminal only; then the model and effort the one chosen
/// starts with.
private struct StartAgents: View {
    let now: StartNow
    @Environment(Fleet.self) private var fleet

    private var draft: StartDraft { fleet.startDraft }

    var body: some View {
        Section {
            if let computer = now.computer {
                if let profiles = computer.agentProfiles {
                    ForEach(profiles.filter { !$0.hidden || $0.id == now.agent }) { profile in
                        choice(profile.id, profile.title, told(profile, on: computer))
                    }
                } else {
                    ForEach(computer.installedAgents, id: \.self) { choice($0, AgentName.title($0), nil) }
                }
            }
            choice("", String(localized: "Terminal Only"), nil)
        }
        if let profile = now.profile, let computer = now.computer {
            let choices = ProfileChoices(profile: profile, list: computer.models(of: profile.agent))
            if choices.hasModels || !profile.model.isEmpty {
                Section {
                    further(
                        "Model", choices.modelValue(now.choice), choices.modelItems(now.choice),
                        chosen(\.id) { choices.choosing($0, after: now.choice) })
                    let efforts = choices.effortItems(now.choice)
                    if !efforts.isEmpty {
                        further(
                            "Effort", choices.effortValue(now.choice), efforts,
                            chosen(\.effort) { ModelSelection(id: now.choice.id, effort: $0) })
                    }
                }
            }
        }
    }

    /// A menu further: its row says what is chosen there now.
    private func further(
        _ name: LocalizedStringKey, _ value: String, _ items: [MenuChoice], _ selection: Binding<String>
    ) -> some View {
        Menu {
            Picker(name, selection: selection) {
                ForEach(items) { Text(verbatim: $0.title).tag($0.id) }
            }
            .pickerStyle(.inline).labelsHidden()
        } label: {
            Text(name)
            Text(verbatim: value)
        }
    }

    /// Chosen for the agent in front, which is then the one chosen too.
    private func chosen(
        _ part: KeyPath<ModelSelection, String>, _ change: @escaping (String) -> ModelSelection
    ) -> Binding<String> {
        Binding(
            get: { now.choice[keyPath: part] },
            set: {
                draft.choose(agent: now.agent)
                draft.model = change($0)
            })
    }

    /// What is known of an account's plan: that it is signed out, or used
    /// up and what starts instead, else what is left.
    private func told(_ profile: AgentProfile, on computer: Computer) -> String? {
        let plan = computer.plans[profile.id]
        return plan?.problem == .signedOut
            ? String(localized: "Not signed in")
            : ProfileWords.usedUp(computer, profile) ?? PlanWords.row(plan)?.words
    }

    private func choice(_ agent: String, _ title: String, _ told: String?) -> some View {
        Toggle(isOn: Binding(get: { now.agent == agent }, set: { _ in draft.choose(agent: agent) })) {
            Text(verbatim: title)
            if let told { Text(verbatim: told) }
        }
    }
}

/// The title's menu: every project of the computers that are reached, and a
/// folder to make one of.
private struct StartProjects: View {
    let now: StartNow
    @Environment(Fleet.self) private var fleet
    @Environment(\.colorScheme) private var scheme

    /// One project of one computer.
    private struct Place: Hashable {
        let computer: UUID
        let root: Data
    }

    var body: some View {
        let hosts = fleet.workspaceComputers
        let chosen = Binding<Place?>(
            get: {
                guard let computer = now.computer, let source = now.source else { return nil }
                return Place(computer: computer.id, root: Data(source.root.utf8))
            },
            set: { place in
                guard let place, let host = hosts.first(where: { $0.id == place.computer }) else { return }
                fleet.startDraft.move(to: host.projects.groups.first { $0.id == place.root }?.primary, on: host.id)
            })
        // Several computers name their projects' sections.
        ForEach(hosts) { host in
            Picker(selection: chosen) {
                ForEach(host.projects.groups.filter { $0.primary.map(host.projects.canStart) == true }) { group in
                    Label {
                        Text(verbatim: host.projects.projectName(group))
                    } icon: {
                        tile(group, on: host)
                    }
                    .tag(Optional(Place(computer: host.id, root: group.id)))
                }
            } label: {
                if hosts.count > 1 { Text(verbatim: fleet.computerName(host)) } else { Text("Project") }
            }
            .pickerStyle(.inline).labelsVisibility(hosts.count > 1 ? .visible : .hidden)
        }
        if let host = now.computer, host.canInteract, now.known {
            Section {
                Button("Open Folder…", systemImage: "folder.badge.plus") { fleet.openFolder(on: host) }
            }
        }
    }

    /// Its tile, as the list of the workspaces shows it.
    private func tile(_ group: Projects.Group, on host: Computer) -> Image {
        let tile = host.projects.tile(root: String(decoding: group.id, as: UTF8.self))
        return Image(
            uiImage: ProjectHue.picture(
                letters: tile?.letters ?? Computer.letters(group.name), hue: tile?.hue ?? 0, dark: scheme == .dark))
    }
}

// MARK: The field

/// The field as a chat has it: "+", the words, and Send.
private struct StartField: View {
    var typing: FocusState<Bool>.Binding
    /// The page is a low one, as over the keyboard on a small screen.
    let low: Bool
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        @Bindable var draft = fleet.startDraft
        let now = StartNow(fleet)
        // Sent: the field is free, and waits for the conversation.
        let waits = draft.sent != nil
        let words = waits ? "" : draft.words
        let id = draft.id
        let ready = !waits && now.ready
        let asks = draft.sent?.order.asks ?? (!now.known || now.asks)
        // Words in the largest type leave room for what stands over them.
        let lines = !type.isAccessibilitySize ? 5 : low ? 2 : 3
        VStack(alignment: .leading, spacing: 0) {
            if !waits, !draft.files.isEmpty || draft.reading > 0 {
                FieldFiles(files: $draft.files, stop: draft.reading > 0 ? { draft.stopReading() } : nil)
            }
            ChatFieldRow(sparing: fleet.sideBar) {
                AddFiles(target: draft.target) { EmptyView() }
                    .disabled(waits || !asks)
                    .accessibilityIdentifier("new-workspace-attach")
                TextField(
                    text: Binding(get: { words }, set: { draft.write($0, for: id) }), prompt: Text(verbatim: ""),
                    axis: .vertical
                ) {
                    question(now, asks: asks)
                }
                .accessibilityIdentifier(waits ? "" : "new-workspace-task")
                .asking(words.isEmpty ? [question(now, asks: asks)] : [])
                .chatFont(size: ChatType.text).lineLimit(1...lines).focused(typing)
                .padding(.vertical, 11).frame(maxWidth: .infinity, alignment: .leading)
                .disabled(waits)
                Button {
                    typing.wrappedValue = false
                    fleet.sendNewWork()
                } label: {
                    ChatRound(
                        symbol: "arrow.up", ink: ready ? Color.white : Color.secondary,
                        ground: ready ? AnyShapeStyle(Brand.blue) : AnyShapeStyle(Plane.field))
                }
                .buttonStyle(.plain).disabled(!ready)
                .keyboardShortcut(.return, modifiers: .command)
                .accessibilityLabel(Text("Start"))
                .accessibilityIdentifier("start-workspace")
                // The words once more and as many lines as the field shows at
                // most: unseen, what the row is measured by.
                ForEach([words + "\u{200B}", String(repeating: "\n", count: lines - 1)], id: \.self) { words in
                    Text(verbatim: words).chatFont(size: ChatType.text)
                        .padding(.vertical, 11).frame(maxWidth: .infinity, alignment: .leading)
                        .hidden().accessibilityHidden(true)
                }
            }
        }
        .padding(.horizontal, 4)
        .glassEffect(.regular, in: .rect(cornerRadius: 24))
    }
    /// What is asked for. In the largest type a question would be cut.
    private func question(_ now: StartNow, asks: Bool) -> Text {
        if type.isAccessibilitySize { return asks ? Text("Message") : Text("Name") }
        return asks ? Text("What should \(AgentName.title(now.program)) do?") : Text("Name it, or just start")
    }
}
