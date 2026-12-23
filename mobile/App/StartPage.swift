import MoonshipBridge
import SwiftUI

/// New work, in the session's own frame: a conversation that has not begun.
/// Its title is the project, a menu of the projects. Over the field stand
/// who does it and where it starts, and above them the project's last
/// conversations, to go on with one of those instead. Send starts it; the
/// words stand there as said, and the page goes over into the session.
struct StartPage: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @FocusState private var typing: Bool
    /// What the system keeps free below the page: its own room, or the keyboard.
    @State private var below: CGFloat = 0
    /// How tall the page is, its field, and the chips on that.
    @State private var height = CGFloat.infinity
    @State private var field: CGFloat = 0
    @State private var chips: CGFloat = 0
    /// The computer has kept the page waiting for its projects.
    @State private var slow = false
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
        // Where there is no project yet, its folder comes first.
        .task(id: draft.asked) { if draft.typing, !covered, !now.known || now.source != nil { typing = true } }
        .modifier(StartReads(now: now, slow: $slow))
    }

    private func title(_ now: StartNow) -> String {
        guard let source = now.source, let computer = now.computer else { return String(localized: "New Workspace") }
        return computer.projects.projectName(for: source)
    }

    /// What it is, and on which computer where there are several.
    private func subtitle(_ now: StartNow) -> String {
        let place = fleet.computers.count > 1 ? now.computer.map { fleet.computerName($0) } : nil
        let what =
            now.source == nil ? nil : String(localized: "new-workspace.subtitle", defaultValue: "New workspace")
        return [what, place].compactMap { $0 }.joined(separator: " · ")
    }

    private func foot(_ now: StartNow) -> some View {
        let claim = now.claim(slow: slow)
        let bottom = Measure.foot(below: below, column: fleet.sideBar)
        // What the field leaves over it, for the chips and what is said. In
        // the largest type the keyboard may leave too little for both: what
        // is said comes first, and the chips are back once it is down.
        let room = height - 6 - bottom - field - Measure.gap
        let beside = room - chips - Measure.gap
        let cramped = claim != nil && type.isAccessibilitySize && beside < Measure.line * 3
        return VStack(alignment: .leading, spacing: Measure.gap) {
            if let claim {
                AtMost(height: max(Measure.line, cramped ? room : beside)) { StartNotice(claim: claim, now: now) }
                    .clipShape(.rect(cornerRadius: Measure.corner))
            }
            if draft.sent == nil, !cramped {
                StartChips()
                    .onGeometryChange(for: CGFloat.self) {
                        $0.size.height
                    } action: {
                        chips = $0
                    }
            }
            StartField(typing: $typing)
                .onGeometryChange(for: CGFloat.self) {
                    $0.size.height
                } action: {
                    field = $0
                }
        }
        .frame(maxWidth: measure)
        .padding(.horizontal, Measure.edge).padding(.top, 6).padding(.bottom, bottom)
        .animation(.snappy(duration: 0.25), value: claim)
        .animation(.snappy(duration: 0.25), value: cramped)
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
/// they have not come, the project's branches, the conversations, and what
/// the agent's plan and models are.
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
            .task(id: Asking(now, of: now.source?.id.key)) { await readBranches() }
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

    /// The branches read before stand meanwhile, so that nothing moves.
    private func readBranches() async {
        guard now.known, !now.gone, let computer = now.computer, computer.canInteract, let bridge = computer.bridge,
            let source = now.source, source.isGit
        else { return }
        var bases = [WorkspaceBase]()
        do {
            bases = try await bridge.workspaces(in: source, named: !computer.projects.older).bases
        } catch WorkspaceIssue.noHistory {
            // In Git, without a commit yet: there is no branch to start from.
        } catch { return }
        guard !Task.isCancelled else { return }
        fleet.startDraft.branches = .init(computer: computer.id, source: source.id.key, bases: bases)
    }
}

// MARK: Above the field

/// The room over the field: the last conversations of the project; what was
/// said, once it is sent; else who will answer, or what is missing.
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
                let recent = recent
                if recent.isEmpty {
                    StartBeginning(now: now).opacity(reading ? 0 : 1)
                        .contentShape(.rect).onTapGesture(perform: rest)
                } else {
                    list(recent)
                }
            }
        }
        .onGeometryChange(for: CGFloat.self) {
            $0.size.width
        } action: {
            width = $0
        }
    }

    private func list(_ talks: [Conversation]) -> some View {
        List {
            Group {
                TitleRow("Resume", first: true, close: fleet.sideBar).dynamicTypeSize(...DynamicTypeSize.accessibility2)
                ForEach(talks, id: \.key) { row($0).frame(minHeight: 34) }
                    .listRowInsets(.init(top: 9, leading: Measure.margin, bottom: 9, trailing: Measure.margin))
                    .listRowSeparator(.hidden)
            }
            .listRowBackground(Color.clear)
        }
        .listStyle(.plain).clearTop().scrollContentBackground(.hidden)
        .environment(\.defaultMinListRowHeight, 1)
        .scrollDismissesKeyboard(.interactively)
        .gesture(TapBesideRows(action: rest))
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
            words
            Color.clear
        }
        .padding(.horizontal, Measure.edge * 2)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .opacity(now.known ? 1 : 0)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("new-workspace-beginning")
    }

    private var words: some View {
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
    /// The last try did not start.
    case failed(String)
    /// It cannot go as it is written.
    case stays(String)
    /// Files chosen for it are not on this device any more.
    case missing(String)
    /// The agent's plan is used up.
    case spent(String)
    /// The agent is signed out there.
    case out(String)

    /// It stands with a way on.
    var leadsOn: Bool {
        switch self {
        case .net, .unread: true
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
            if let failure = computer.projects.failure { return .unread(failure) }
            return slow ? .waits : nil
        }
        if let problem = draft.problem { return .failed(problem) }
        if let stays { return .stays(stays) }
        if !draft.missing.isEmpty { return .missing(KeptFile.gone(draft.missing)) }
        guard let profile, let plan = computer.plans[profile.id] else { return nil }
        // In a Terminal the agent asks for the sign-in itself.
        if plan.problem == .signedOut {
            return chat ? PlanProblem.sentence(plan, agent: profile.agent).map { .out($0) } : nil
        }
        return spent(profile, plan, on: computer).map { .spent($0) }
    }

    /// "Claude Code · Work is used up until 14:30", and who starts in its place.
    private func spent(_ profile: AgentProfile, _ plan: PlanReading, on computer: Computer) -> String? {
        let clock = computer.clockNow
        guard let until = plan.usedUp(now: clock) else { return nil }
        let other = computer.fallback(for: profile.id).flatMap { id in computer.agentProfiles?.first { $0.id == id } }
        let when = until.map { ProfileWords.when($0, now: clock) }
        switch (when, other?.title) {
        case (let when?, let other?):
            return String(localized: "\(profile.title) is used up until \(when). \(other) starts instead.")
        case (let when?, nil): return String(localized: "\(profile.title) is used up until \(when).")
        case (nil, let other?): return String(localized: "\(profile.title) is used up. \(other) starts instead.")
        case (nil, nil): return String(localized: "\(profile.title) is used up.")
        }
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
                .failed, text: Text(verbatim: why), actionTitle: Text("Try Again"), actionID: "new-workspace-read"
            ) {
                if let computer = now.computer { computer.projects.retry(on: computer) }
            }
        case .failed(let why):
            NetLine(.failed, text: Text(verbatim: why)).accessibilityIdentifier("new-workspace-problem")
        case .stays(let why), .missing(let why), .out(let why): NetLine(.needsYou, text: Text(verbatim: why))
        case .spent(let why): NetLine(.limited, text: Text(verbatim: why))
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

// MARK: The chips

/// What the two chips say. Nothing is guessed: until the computer has told
/// what it has, they say what they last said of it, or are not there.
struct StartChipWords: Equatable {
    let computer: UUID
    /// The agent and its account; "Terminal Only".
    let agent: String
    /// The agent's program, for its mark; nil for a Terminal only.
    let program: String?
    /// There are agents to choose from.
    let agents: Bool
    /// The model where it is not the profile's own, and that an agent which
    /// can be a chat starts in a Terminal.
    let how: String?
    let place: String
    /// It works in the project's own folder.
    let folder: Bool
    /// There are branches to choose from.
    let branches: Bool

    @MainActor init?(_ now: StartNow) {
        guard now.known, let computer = now.computer, now.source != nil else { return nil }
        self.computer = computer.id
        agent = now.agent.isEmpty ? String(localized: "Terminal Only") : now.title
        program = now.agent.isEmpty ? nil : now.program
        agents = computer.hasAgents
        let model = now.choice == now.own ? nil : now.model ?? String(localized: "Default")
        how =
            [model, now.canChat && !now.chat ? String(localized: "Terminal") : nil]
            .compactMap { $0 }.joined(separator: " · ").nilIfEmpty
        branches = now.git
        folder = now.place == .folder || now.place == .row
        place =
            switch now.place {
            case .main:
                now.defaultBranch.map { String(localized: "New branch · from \(BranchWords.from($0))") }
                    ?? String(localized: "New branch")
            case .from(let branch): String(localized: "New branch · from \(BranchWords.from(branch))")
            case .folder: String(localized: "In the project’s folder")
            case .row: ReviewSource.visible(now.row?.name ?? "")
            }
    }
}

/// Who does it and where it starts, each a press away from the field.
private struct StartChips: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let now = StartNow(fleet)
        // Sent, they go as they were, not with what comes next in the field.
        let told = fleet.startDraft.sent == nil ? StartChipWords(now) : nil
        let words = told ?? fleet.startDraft.chips.flatMap { $0.computer == now.computer?.id ? $0 : nil }
        ScrollView(.horizontal) {
            HStack(spacing: 6) {
                if let words {
                    agent(words, now)
                    place(words, now)
                }
            }
            // As tall without them: nothing moves when they come.
            .frame(minHeight: Measure.target)
            // The words over them have the room at the largest sizes.
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)
            .disabled(told == nil || now.computer?.canInteract != true)
        }
        .scrollIndicators(.hidden).scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        .contentMargins(.horizontal, Measure.edge, for: .scrollContent)
        .mask { ends }
        .padding(.horizontal, -Measure.edge)
        // A finger's height for each, partly in the room around them.
        .padding(.vertical, -ChipMeasure.reach)
        .onChange(of: told, initial: true) { _, told in if let told { fleet.startDraft.chips = told } }
    }

    /// What does not fit fades out beside the field, not under what stands there.
    private var ends: some View {
        HStack(spacing: 0) {
            LinearGradient(colors: [.clear, .black], startPoint: .leading, endPoint: .trailing)
                .frame(width: Measure.edge)
            Color.black
            LinearGradient(colors: [.black, .clear], startPoint: .leading, endPoint: .trailing)
                .frame(width: Measure.edge)
        }
    }

    @ViewBuilder private func agent(_ words: StartChipWords, _ now: StartNow) -> some View {
        let chip = FieldChip(words: words.agent, more: words.how, menu: words.agents) {
            if let program = words.program {
                ListMark(program: program, size: 15)
            } else {
                Image(systemName: "apple.terminal").font(.footnote)
            }
        }
        if words.agents {
            Menu {
                StartAgents(now: now)
            } label: {
                chip
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Agent"))
            .accessibilityValue(Text(verbatim: [words.agent, words.how].compactMap { $0 }.joined(separator: ", ")))
            .accessibilityIdentifier("new-workspace-agent")
        } else {
            // No agent on the computer: there is only its Terminal.
            chip.accessibilityElement(children: .combine).accessibilityIdentifier("new-workspace-agent")
        }
    }

    @ViewBuilder private func place(_ words: StartChipWords, _ now: StartNow) -> some View {
        let chip = FieldChip(words: words.place, menu: words.branches) {
            Image(systemName: words.folder ? "folder" : "arrow.triangle.branch").font(.footnote)
        }
        if words.branches {
            Menu {
                StartPlaces(now: now)
            } label: {
                chip
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Branch"))
            .accessibilityValue(Text(verbatim: words.place))
            .accessibilityIdentifier("new-workspace-branch")
        } else {
            // Not in Git, or without a commit yet: there is only its folder.
            chip.accessibilityElement(children: .combine).accessibilityIdentifier("new-workspace-branch")
        }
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
    var menu = true
    @ViewBuilder let sign: Sign
    /// The widest its words stand; longer ones are cut in the middle, where
    /// two branches or accounts of one kind are alike.
    @ScaledMetric(relativeTo: .subheadline) private var widest: CGFloat = 230

    init(words: String, more: String? = nil, menu: Bool = true, @ViewBuilder sign: () -> Sign) {
        self.words = words
        self.more = more
        self.menu = menu
        self.sign = sign()
    }

    var body: some View {
        // Close enough for an agent and a new branch from main to stand
        // whole over the field of the narrowest phone.
        HStack(spacing: 5) {
            sign.accessibilityHidden(true)
            Text(verbatim: words).truncationMode(.middle).frame(maxWidth: widest)
            if let more { Text(verbatim: more).foregroundStyle(Ink.secondary).frame(maxWidth: widest) }
            if menu {
                Image(systemName: "chevron.down").font(.caption2.weight(.bold)).foregroundStyle(.secondary)
                    .accessibilityHidden(true)
            }
        }
        .font(.subheadline.weight(.medium)).lineLimit(1)
        .padding(.horizontal, 11).frame(minHeight: ChipMeasure.height)
        .background(Plane.field, in: .capsule)
        .padding(.vertical, ChipMeasure.reach).contentShape(.rect)
    }
}

/// The agents of the computer, one start of each account, and a Terminal
/// only; then the form of the one chosen, and the model and effort it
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
        if now.canChat {
            Picker("Form", selection: Binding(get: { now.chat }, set: { draft.chat = $0 })) {
                Label("Chat", systemImage: ConversationForm.chat.symbol).tag(true)
                Label("Terminal", systemImage: ConversationForm.terminal.symbol).tag(false)
            }
            .pickerStyle(.inline).labelsHidden()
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

    /// Why an account may not answer: signed out, or its plan used up.
    private func told(_ profile: AgentProfile, on computer: Computer) -> String? {
        computer.plans[profile.id]?.problem == .signedOut
            ? String(localized: "Not signed in") : ProfileWords.usedUp(computer, profile)
    }

    private func choice(_ agent: String, _ title: String, _ told: String?) -> some View {
        Toggle(isOn: Binding(get: { now.agent == agent }, set: { _ in draft.choose(agent: agent) })) {
            Text(verbatim: title)
            if let told { Text(verbatim: told) }
        }
    }
}

/// Where it starts: a new branch from the default one, from the one it was
/// opened beside, or from another; or the project's own folder.
private struct StartPlaces: View {
    let now: StartNow
    @Environment(Fleet.self) private var fleet

    /// The branches named here besides the default one: of the row it was
    /// opened from, and the one chosen.
    private var named: [String] {
        let row = fleet.startDraft.row?.branch
        var names = [row].compactMap { $0 }.filter { !$0.isEmpty && $0 != now.defaultBranch }
        if case .from(let branch) = now.place, !names.contains(branch) { names.append(branch) }
        return names
    }

    var body: some View {
        choice(
            .main,
            now.defaultBranch.map { String(localized: "New Branch, from \(BranchWords.from($0))") }
                ?? String(localized: "New Branch"))
        ForEach(named, id: \.self) { branch in
            choice(.from(branch), String(localized: "New Branch, from \(BranchWords.from(branch))"))
        }
        if let bases = now.branches?.bases, bases.count > 1 {
            Button("Other Branch…") { fleet.panel = .branches }.accessibilityIdentifier("new-workspace-other-branch")
        }
        // A computer of before 0.16 keeps one workspace to a folder.
        if now.sharesFolder { choice(.folder, String(localized: "In the Project’s Folder")) }
    }

    private func choice(_ place: StartPlace, _ title: String) -> some View {
        Toggle(isOn: Binding(get: { now.place == place }, set: { _ in fleet.startDraft.place = place })) {
            Text(verbatim: title)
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

/// Every branch of the project, on the computer and on its remotes, to find
/// the one a new branch starts from.
struct BranchPicker: View {
    @Environment(Fleet.self) private var fleet
    @State private var query = ""

    var body: some View {
        let now = StartNow(fleet)
        let search = CommandSearch(query)
        let found = (now.branches?.bases ?? []).filter { search.isEmpty || search.score($0.name) != nil }
        let first = now.defaultBase?.name
        List(found) { base in
            let place = base.name == first ? StartPlace.main : .from(base.name)
            Button {
                fleet.startDraft.place = place
                fleet.panel = nil
            } label: {
                HStack(spacing: 12) {
                    Image(systemName: base.remote ? "cloud" : "arrow.triangle.branch")
                        .foregroundStyle(Ink.secondary).frame(width: 24)
                    Text(verbatim: base.name).lineLimit(2).truncationMode(.middle)
                    Spacer(minLength: 6)
                    if now.place == place {
                        Image(systemName: "checkmark").font(.body.weight(.semibold)).foregroundStyle(Brand.blue)
                    } else {
                        Text(verbatim: base.short).font(.footnote.monospaced()).foregroundStyle(Ink.tertiary)
                    }
                }
                .contentShape(.rect)
            }
            .foregroundStyle(.primary)
            .accessibilityAddTraits(now.place == place ? .isSelected : [])
            .accessibilityIdentifier("branch-" + base.name)
            .listRowBackground(Color.clear).listSectionSeparator(.hidden, edges: .top)
        }
        .listStyle(.plain).clearTop().scrollContentBackground(.hidden)
        .overlay { if found.isEmpty { ContentUnavailableView.search(text: query) } }
        .searchable(
            text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: Text("Find a branch")
        )
        .literalInput()
        .sheetTitle("Other Branch")
    }
}

// MARK: The field

/// The field as a chat has it: "+", the words, and Send.
private struct StartField: View {
    var typing: FocusState<Bool>.Binding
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
        // Words in the largest type leave room for what is said over them.
        let lines = type.isAccessibilitySize ? 3 : 5
        VStack(alignment: .leading, spacing: 0) {
            if !waits, !draft.files.isEmpty || draft.reading > 0 {
                FieldFiles(files: $draft.files, stop: draft.reading > 0 ? { draft.stopReading() } : nil)
            }
            ChatFieldRow(sparing: fleet.sideBar) {
                AddFiles(target: draft.target) { EmptyView() }
                    .disabled(waits || !asks)
                    .accessibilityIdentifier("new-workspace-attach")
                TextField(
                    text: Binding(get: { words }, set: { draft.write($0, for: id) }), axis: .vertical
                ) {
                    // At the largest sizes the question would be cut.
                    !asks ? Text("Name") : type.isAccessibilitySize ? Text("Message") : Text("What should be done?")
                }
                .chatFont(size: ChatType.text).lineLimit(1...lines).focused(typing)
                .padding(.vertical, 11).frame(maxWidth: .infinity, alignment: .leading)
                .disabled(waits)
                .accessibilityIdentifier(waits ? "" : "new-workspace-task")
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
}
