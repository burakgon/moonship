import MoonshipBridge
import SwiftUI

/// One scheduled task, on its computer.
struct TaskAt: Hashable {
    let computer: UUID
    let id: String
}

/// What the Tasks place keeps while another is in front: the task that is
/// open, beside its list or over it, and what was just done to one.
@MainActor @Observable
final class TasksPlace {
    var visibility = NavigationSplitViewVisibility.all
    var column = NavigationSplitViewColumn.sidebar
    var chosen: TaskAt?
    /// The run whose whole answer is open on its task's page.
    fileprivate var unfolded: String?
    fileprivate var said: Said?
    fileprivate var about: TaskAt?

    /// Says what was done to a task, or why it was not: on its page where
    /// that is in sight, else at the list's foot.
    func say(_ words: String, about task: TaskAt) {
        withAnimation(.snappy) {
            about = task
            said = Said(words)
        }
    }
}

extension Fleet {
    /// Opens a scheduled task's page, over its place's list or beside it.
    func openTask(_ id: String, on host: Computer) {
        tasksPlace.chosen = TaskAt(computer: host.id, id: id)
        tasksPlace.column = .detail
        panel = nil
        homeTab = .tasks
    }

    /// The switch of a task, in its row and on its page: a refusal is said,
    /// and the switch goes back.
    fileprivate func turn(_ task: ScheduledTask, _ on: Bool, on host: Computer) {
        let book = taskBook(host)
        let at = TaskAt(computer: host.id, id: task.id)
        Task {
            if let why = await book.turn(task.id, on, host.projectAnswer) {
                tasksPlace.say(TaskWords.refusal(why.words), about: at)
            }
        }
    }
}

/// Tasks: every computer's scheduled tasks, and the page of the one chosen.
struct TasksPage: View {
    var hinge: CGFloat?
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @State private var seen = false
    /// The form's sheet, shown while the fleet's draft is open: a moment
    /// after this page came, where it came with it ("Repeat This…").
    @State private var forming = false

    private struct Reading: Equatable {
        let seen: Bool
        let hosts: [UUID]
    }
    private var hosts: [Computer] { fleet.computers.filter { $0.profile.mode == .moonship && $0.canInteract } }

    var body: some View {
        @Bindable var place = fleet.tasksPlace
        PlaceSplit(visibility: $place.visibility, column: $place.column, hinge: hinge) {
            TasksList()
        } detail: {
            NavigationStack {
                if let at = place.chosen, let host = fleet.computers.first(where: { $0.id == at.computer }) {
                    TaskPage(host: host, id: at.id).id(at).hidesPlaces(inFront: place.column == .detail)
                } else {
                    ContentUnavailableView("Choose a task", systemImage: HomeTab.tasks.symbol)
                }
            }
        }
        // The form over the place, kept by the fleet: it stays through a turn
        // of the screen and the fold, and comes back as it was left.
        .sheet(
            isPresented: Binding(
                get: { forming },
                set: {
                    forming = $0
                    if !$0 { fleet.taskDraft.open = false }
                })
        ) {
            TaskFormSheet()
        }
        .onChange(of: fleet.taskDraft.open) { _, open in forming = open }
        // Another place that comes in front puts it away, its words kept.
        .onChange(of: fleet.homeTab) { _, tab in if tab != .tasks { fleet.taskDraft.open = false } }
        .task {
            guard fleet.taskDraft.open, !forming else { return }
            try? await Task.sleep(for: .milliseconds(450))
            forming = fleet.taskDraft.open
        }
        .onAppear { seen = true }
        .onDisappear { seen = false }
        // Read again while the place is seen: a run begins and ends by itself.
        .task(id: Reading(seen: seen && phase == .active, hosts: hosts.map(\.id))) {
            guard seen && phase == .active else { return }
            while !Task.isCancelled {
                let books = hosts.map { ($0, fleet.taskBook($0)) }
                await withDiscardingTaskGroup { group in
                    for (host, book) in books { group.addTask { await book.read(host) } }
                }
                let busy = books.contains { $0.1.tasks.contains(where: \.running) }
                try? await Task.sleep(for: .seconds(busy ? 5 : 20))
            }
        }
    }
}

// MARK: - The list

private struct TasksList: View {
    @Environment(Fleet.self) private var fleet

    /// What a computer has to show here.
    private enum Stand: Equatable {
        case tasks, empty, asking, away, older
        /// Which it has is not known: its file of them could not be read.
        case unread
        case failed(Refusal)
    }

    private var hosts: [Computer] { fleet.computers.filter { $0.profile.mode == .moonship } }
    private var lone: Computer? { hosts.count == 1 ? hosts.first : nil }
    /// Where New Task begins: a computer that takes tasks, the one on screen
    /// first. Its form offers the others.
    private var maker: Computer? {
        let able = hosts.filter { host in
            let book = fleet.taskBooks[host.id]
            return host.canInteract && book?.older != true && book?.unreadable != true
        }
        return able.first { $0 === fleet.current } ?? able.first
    }

    private func stand(_ host: Computer) -> Stand {
        let book = fleet.taskBooks[host.id]
        if book?.tasks.isEmpty == false { return .tasks }
        guard host.online else { return .away }
        switch book?.state {
        case nil, .asking?: return .asking
        case .failed(let why)?: return book?.older == true ? .older : .failed(why)
        case .ready(let book)?: return book.unreadable ? .unread : .empty
        }
    }

    var body: some View {
        let stands = hosts.map { ($0, stand($0)) }
        // Where nothing is to be listed, one sentence stands for them all.
        let bare = !stands.contains { $0.1 == .tasks }
        List {
            ForEach(stands, id: \.0.id) { host, stand in
                Section {
                    if lone == nil, stand != .away, !(bare && stand == .empty && warning(of: host).isEmpty) {
                        TitleRow(Text(verbatim: fleet.computerName(host)), first: host === stands.first?.0)
                    }
                    section(host, stand, bare: bare)
                }
            }
        }
        .listStyle(.plain)
        .environment(\.defaultMinListRowHeight, 30)
        .accessibilityIdentifier("tasks-page")
        // Over the list's name: under it, its button would go by that too.
        .overlay { if bare { emptiness(stands.map(\.1)) } }
        .pageFoot { PlaceFoot(lone: lone, said: said) }
        .navigationTitle("Scheduled Tasks").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(PlaceFoot.subtitle(lone))
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button("New Task", systemImage: "plus", action: make)
                    .disabled(maker == nil).accessibilityIdentifier("task-new")
            }
        }
        .refreshable {
            for host in hosts where host.canInteract { await fleet.taskBook(host).read(host) }
        }
    }

    private func make() { if let maker { fleet.newTask(on: maker) } }

    @ViewBuilder private func section(_ host: Computer, _ stand: Stand, bare: Bool) -> some View {
        switch stand {
        case .tasks:
            if let book = fleet.taskBooks[host.id] {
                if !host.online {
                    hosts.awayLine(of: host)?.planeRow()
                } else if book.stale {
                    silent(host)
                } else {
                    warned(host)
                }
                ForEach(book.tasks) { row($0, on: host, book) }
            }
        case .away: hosts.awayLine(of: host)?.planeRow()
        case .empty:
            if lone == nil { warned(host) }
            if !bare { sentence(Text("No tasks"), Ink.secondary) }
        case .unread:
            if lone == nil {
                failed(Text("The tasks could not be read"), host)
                warned(host)
            }
        case .asking: if !bare { sentence(Text("Reading…"), Ink.secondary) }
        case .older:
            if lone == nil || !bare {
                UpdateLine(words: Text("Update Moonship there to schedule tasks on it."), host: host)
                    .font(.subheadline).planeRow()
            }
        case .failed(let why):
            if why.unanswered { silent(host) } else { failed(Text(verbatim: TaskWords.refusal(why.words)), host) }
        }
    }

    private func sentence(_ words: Text, _ ink: Color) -> some View {
        words.font(.subheadline).foregroundStyle(ink).planeRow()
    }

    /// Why it runs none of its tasks now, or why they could not be read.
    private func warning(of host: Computer) -> String {
        ChatWords.sentences(fleet.taskBooks[host.id]?.warning ?? "")
    }

    @ViewBuilder private func warned(_ host: Computer) -> some View {
        let words = warning(of: host)
        if !words.isEmpty { sentence(Text(verbatim: words), Ink.waitingText) }
    }

    private func silent(_ host: Computer) -> some View {
        failed(Text("\(fleet.computerName(host)) did not answer"), host)
    }

    private func failed(_ words: Text, _ host: Computer) -> some View {
        NetLine(.failed, text: words, actionTitle: Text("Try Again"), actionID: "tasks-again") {
            Task { await fleet.taskBook(host).read(host) }
        }
        .planeRow()
    }

    private func row(_ task: ScheduledTask, on host: Computer, _ book: TaskBook) -> some View {
        let at = TaskAt(computer: host.id, id: task.id)
        let lit = fleet.expanded && fleet.tasksPlace.chosen == at
        return TaskLine(task: task, host: host, book: book, lit: lit)
            .listRowInsets(EdgeInsets(top: 9, leading: Measure.margin, bottom: 9, trailing: Measure.margin))
            .listRowSeparator(.hidden)
            .rowFace(lit: lit)
    }

    /// Nothing was done, or not here: the page of the task says it.
    private var said: Binding<Said?> {
        let place = fleet.tasksPlace
        let onPage = place.about == place.chosen && (fleet.expanded || place.column == .detail)
        return Binding(get: { onPage ? nil : place.said }, set: { place.said = $0 })
    }

    @ViewBuilder private func emptiness(_ stands: [Stand]) -> some View {
        if stands.isEmpty {
            ContentUnavailableView(
                "No tasks", systemImage: HomeTab.tasks.symbol,
                description: Text("These come from computers that run Moonship.").foregroundStyle(Ink.secondary))
        } else if stands.contains(.empty) {
            let why = lone.map(warning(of:)) ?? ""
            ContentUnavailableView {
                Label("No tasks", systemImage: HomeTab.tasks.symbol)
            } description: {
                (why.isEmpty ? Text("Run an agent on a schedule.") : Text(verbatim: why)).foregroundStyle(Ink.secondary)
            } actions: {
                Button("New Task", action: make).mainWay()
                    .disabled(maker == nil).accessibilityIdentifier("task-first")
            }
        } else if stands.contains(.asking) {
            ProgressView()
        } else if let lone {
            if stands == [.unread] {
                TasksUnread(host: lone, id: "tasks-again")
            } else if stands == [.older] {
                ContentUnavailableView {
                    Label("No tasks", systemImage: HomeTab.tasks.symbol)
                } description: {
                    Text("Update Moonship there to schedule tasks on it.").foregroundStyle(Ink.secondary)
                } actions: {
                    UpdateWay(host: lone)
                }
            } else if stands == [.away], !lone.returns {
                // The way to reach it is at the foot.
                ContentUnavailableView("\(fleet.computerName(lone)) is not connected", systemImage: "wifi.slash")
            }
        }
    }
}

/// In the place of a computer's tasks where its file of them could not be
/// read: that, and why, in its words. It is no page without tasks.
private struct TasksUnread: View {
    let host: Computer
    let id: String
    @Environment(Fleet.self) private var fleet
    @State private var asking = false

    var body: some View {
        // In the largest text it is taller than a cover, and scrolls.
        ViewThatFits(in: .vertical) {
            said
            ScrollView { said }
        }
    }

    private var said: some View {
        ContentUnavailableView {
            Label("The tasks could not be read", systemImage: HomeTab.tasks.symbol)
        } description: {
            Text(verbatim: ChatWords.sentences(fleet.taskBooks[host.id]?.warning ?? "")).foregroundStyle(Ink.secondary)
        } actions: {
            Button(action: again) {
                Text("Try Again").opacity(asking ? 0 : 1)
                    .overlay { if asking { ProgressView().controlSize(.small) } }
            }
            .quietWay().disabled(asking).accessibilityIdentifier(id)
        }
    }

    private func again() {
        Task {
            asking = true
            await fleet.taskBook(host).read(host)
            asking = false
        }
    }
}

/// A task as a clock lists its alarms: what and when, and its switch; at
/// its head how its last run ended.
private struct TaskLine: View {
    let task: ScheduledTask
    let host: Computer
    let book: TaskBook
    let lit: Bool
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1

    private var on: Bool { book.isOn(task) }
    private var whose: String { TaskWords.whose(task, on: host) }
    private var second: String { TaskWords.second(task, on: on, of: whose, now: book.clock, zone: book.zone) }
    private var added: String { on || task.by.isEmpty ? "" : TaskWords.added(by: task.by) }

    var body: some View {
        let signs = min(scale, 1.5)
        let sign = StatusGlyph(state: TaskWords.sign(task), size: 18 * signs).frame(width: 20 * signs)
        Group {
            if type.isAccessibilitySize {
                // Words this large have the row's whole width, under its sign
                // and its switch, which stand nearer to them than to the row
                // above.
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        sign
                        Spacer(minLength: 0)
                        turns
                    }
                    opens { words }
                }
                .padding(.vertical, 8)
            } else {
                HStack(spacing: 12) {
                    opens {
                        HStack(spacing: 12) {
                            sign
                            words
                        }
                    }
                    turns
                }
            }
        }
        .opacity(host.online ? 1 : 0.6)
    }

    private func opens(@ViewBuilder _ label: () -> some View) -> some View {
        Button {
            fleet.openTask(task.id, on: host)
        } label: {
            label().contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(
            Text(
                verbatim: [
                    task.name, task.running || task.asks ? "" : task.last.map { TaskWords.end($0.end) } ?? "", second,
                    added,
                ]
                .filter { !$0.isEmpty }.joined(separator: ", "))
        )
        .accessibilityAddTraits(lit ? .isSelected : [])
        .accessibilityIdentifier("task-" + task.id)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(verbatim: task.name).font(.body.weight(.medium)).foregroundStyle(on ? Color.primary : Ink.secondary)
            // Where both have no room on a line, whose it is stands under
            // when, not broken off behind it.
            ViewThatFits(in: .horizontal) {
                Text(verbatim: second).lineLimit(1)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: TaskWords.stands(task, on: on, now: book.clock, zone: book.zone))
                    Text(verbatim: whose).lineLimit(1)
                }
            }
            .font(.subheadline)
            .foregroundStyle(task.asks ? Ink.waitingText : Ink.secondary)
            if !added.isEmpty {
                // Why it does not run, and what lets it: whole at any size.
                Text(verbatim: added).font(.subheadline).foregroundStyle(Ink.waitingText).lineLimit(nil)
            }
        }
        .lineLimit(type.isAccessibilitySize ? 3 : 2)
        // The row grows with its words instead of cutting them.
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var turns: some View {
        Toggle(isOn: Binding(get: { on }, set: { fleet.turn(task, $0, on: host) })) { Text(verbatim: task.name) }
            .labelsHidden().toggleStyle(GreenSwitch())
            .disabled(!host.canInteract)
            .accessibilityIdentifier("task-switch-" + task.id)
    }
}

// MARK: - The page

/// A task read whole: whether it is on and when it runs, its runs, what it
/// says, and where and with what it works. At its foot what can be done now.
struct TaskPage: View {
    let host: Computer
    let id: String
    @Environment(Fleet.self) private var fleet
    /// The task the question is about, as it was when it was asked.
    @State private var deleting: ScheduledTask?
    @State private var everyRun = false
    @State private var everyWord = false
    /// What its conversation has now, for one that goes on in one.
    /// `of`: the conversation it was asked of.
    @State private var talk: (of: String, now: TaskConversationNow?)?

    /// As many runs as show at first.
    private static let runsShown = 5

    /// What a run left that can be opened, the nearest to it first.
    private enum Way {
        case tab(TerminalID)
        case talk(Conversation)
        case workspace(Projects.Row)
    }

    private struct Told: Equatable {
        let run, end: String?
        let running: Bool?
        let reached: Bool
    }

    private var at: TaskAt { TaskAt(computer: host.id, id: id) }
    private var book: TaskBook? { fleet.taskBooks[host.id] }
    private var task: ScheduledTask? { book?.task(id) }

    var body: some View {
        let task = task
        Group {
            if let book, let task {
                Form {
                    head(task, book)
                    history(task, book)
                    words(task)
                    place(task)
                    manners(task)
                }
                .labeledContentStyle(ValueRow())
                .accessibilityIdentifier("task-page")
            } else {
                // Named by itself: a name over it would take that of its button.
                missing
            }
        }
        .pageFoot(cards: true) {
            VStack(spacing: 0) {
                PlaceFoot(lone: host, said: said)
                if host.online, let book, let task { action(task, book) }
            }
        }
        .navigationTitle(Text(verbatim: task?.name ?? "")).navigationBarTitleDisplayMode(.inline)
        .barSubtitle(PlaceFoot.subtitle(host))
        .toolbar { if let task { menu(task) } }
        .alert(
            Text("Delete “\(deleting?.name ?? "")”?"),
            isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }), presenting: deleting
        ) { task in
            Button("Delete", role: .destructive) { delete(task) }.accessibilityIdentifier("task-delete")
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("Its history goes; the workspaces its runs made stay.")
        }
        // Taken away elsewhere, there is nothing left to ask about.
        .onChange(of: task == nil) { _, gone in if gone { deleting = nil } }
        .task(id: Told(run: task?.last?.id, end: task?.last?.end, running: task?.running, reached: host.canInteract)) {
            if host.canInteract { await book?.history(id, on: host) }
        }
        .task(id: Asked(of: task?.place, reached: host.canInteract)) {
            guard host.canInteract else { return }
            if host.conversations.rows == nil { host.conversations.read(on: host) }
            await readTalk()
        }
        .refreshable {
            await book?.read(host)
            await book?.history(id, on: host)
            await readTalk()
        }
    }

    /// What its conversation has now.
    private func readTalk() async {
        guard case .conversation(let agent, let session, _)? = task?.place else { return }
        let answer = await host.projectAnswer(["tasks", "conversation", agent, session])
        guard !Task.isCancelled else { return }
        talk = (session, (try? answer.get()).flatMap(TaskConversationNow.init))
    }

    private var said: Binding<Said?> {
        let place = fleet.tasksPlace
        return Binding(get: { place.about == at ? place.said : nil }, set: { place.said = $0 })
    }

    @ViewBuilder private var missing: some View {
        switch book?.state {
        case .ready(let book)?:
            if book.unreadable {
                TasksUnread(host: host, id: "task-again")
            } else {
                ContentUnavailableView("This task is no longer there", systemImage: HomeTab.tasks.symbol)
            }
        case .failed(let why)? where host.online:
            ContentUnavailableView {
                Label("\(fleet.computerName(host)) did not answer", systemImage: HomeTab.tasks.symbol)
            } description: {
                if !why.unanswered { Text(verbatim: TaskWords.refusal(why.words)).foregroundStyle(Ink.secondary) }
            } actions: {
                Button("Try Again") { Task { await fleet.taskBook(host).read(host) } }.quietWay()
                    .accessibilityIdentifier("task-again")
            }
        default:
            if host.online {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ContentUnavailableView("\(fleet.computerName(host)) is not connected", systemImage: "wifi.slash")
            }
        }
    }

    // MARK: Its groups

    @ViewBuilder private func head(_ task: ScheduledTask, _ book: TaskBook) -> some View {
        let on = book.isOn(task)
        let now = book.clock
        let zone = book.zone
        let warnings = [
            ChatWords.sentences(book.warning),
            on || task.by.isEmpty
                ? "" : String(localized: "Made by \(TaskWords.madeBy(task.by)). Switch it on to let it run."),
            task.barred.isEmpty
                ? "" : String(localized: "\(ChatWords.sentences(task.barred)) Its runs fail until then."),
        ].filter { !$0.isEmpty }
        let apart = TaskTime.apart(zone, name: fleet.computerName(host))
        Section {
            Toggle("On", isOn: Binding(get: { on }, set: { fleet.turn(task, $0, on: host) }))
                .toggleStyle(GreenSwitch()).disabled(!host.canInteract)
                .accessibilityIdentifier("task-switch")
            fact("When", TaskWords.when(task, now: now, zone: zone))
            fact(
                "Next",
                on
                    ? TaskTime.next(task, now: now, zone: zone) ?? String(localized: "No more runs")
                    : String(localized: "Off"))
        } footer: {
            // Only where there is something to say: an empty one takes room too.
            if !warnings.isEmpty || apart != nil {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(warnings, id: \.self) { warning($0) }
                    if let apart { Text(verbatim: apart).foregroundStyle(Ink.secondary) }
                }
            }
        }
    }

    private func warning(_ words: String) -> some View { Text(verbatim: words).foregroundStyle(Ink.waitingText) }

    @ViewBuilder private func history(_ task: ScheduledTask, _ book: TaskBook) -> some View {
        let runs = book.runs(of: task)
        Section {
            if runs.isEmpty { Text("No runs yet.").foregroundStyle(Ink.secondary) }
            ForEach(everyRun ? runs : Array(runs.prefix(Self.runsShown))) { run in
                RunLine(
                    run: run, when: TaskTime.ran(run, now: book.clock, zone: book.zone),
                    go: way(run).map { way in { go(way) } })
            }
            if !everyRun && runs.count > Self.runsShown {
                Button("Show All") { withAnimation(.snappy) { everyRun = true } }
                    .accessibilityIdentifier("task-runs-all")
            }
        } header: {
            CardTitle("History")
        }
        // What is known of them stands over it: the newest is told with its task.
        if host.canInteract && book.untold.contains(task.id) {
            Section {
                NetLine(
                    .failed, text: Text("Its runs could not be read"), actionTitle: Text("Try Again"),
                    actionID: "task-runs-again"
                ) {
                    Task { await book.history(task.id, on: host) }
                }
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
        }
    }

    @ViewBuilder private func words(_ task: ScheduledTask) -> some View {
        if !task.words.isEmpty || task.files > 0 {
            Section {
                if !task.words.isEmpty {
                    let long = task.words.count > 700 || task.words.count(where: \.isNewline) > 11
                    Text(verbatim: task.words).lineLimit(long && !everyWord ? 12 : nil).textSelection(.enabled)
                    if long && !everyWord {
                        Button("Show All") { withAnimation(.snappy) { everyWord = true } }
                            .accessibilityIdentifier("task-words-all")
                    }
                }
                if task.files > 0 {
                    Label {
                        task.files == 1 ? Text("1 file") : Text("\(task.files) files")
                    } icon: {
                        Image(systemName: "paperclip")
                    }
                    .foregroundStyle(Ink.secondary)
                }
            } header: {
                CardTitle("Says")
            }
        }
    }

    @ViewBuilder private func place(_ task: ScheduledTask) -> some View {
        Section {
            if fleet.computers.count(where: { $0.profile.mode == .moonship }) > 1 {
                fact("Computer", fleet.computerName(host))
            }
            switch task.place {
            case .workspace(_, let branch):
                fact("Where", TaskWords.place(inFolder: task.notInGit))
                fact("Project", TaskWords.whose(task, on: host))
                if !branch.isEmpty { fact("Branch", branch) }
                fact("Agent", agent(task))
                fact("Permission", TaskWords.mode(task.may).title)
            case .conversation(let agent, _, let title):
                fact("Where", String(localized: "One Conversation, a New Message Each Run"))
                fact("Conversation", title.isEmpty ? String(localized: "Untitled") : title)
                fact("Agent", AgentName.title(agent))
            }
        } footer: {
            VStack(alignment: .leading, spacing: 6) {
                if case .conversation(_, let session, _) = task.place {
                    let told = talk?.of == session ? talk : nil
                    let runs = TaskWords.runsWith(told?.now, asked: told != nil)
                    Text(verbatim: runs.words).foregroundStyle(runs.ink)
                } else {
                    let about = TaskWords.mode(task.may).about
                    if task.may == "full" { warning(about) } else { Text(verbatim: about) }
                    if task.notInGit {
                        warning(String(localized: "This folder is not in Git: each run works on your only copy."))
                    }
                }
                if !task.by.isEmpty && task.on {
                    Text("\(TaskWords.madeBy(task.by, start: true)): its agent asks first at most")
                }
            }
            .foregroundStyle(Ink.secondary)
        }
    }

    private func manners(_ task: ScheduledTask) -> some View {
        Section {
            fact("Time Limit", TaskWords.limit(task.limit))
            fact("If the Last Run Still Goes", TaskWords.overlap(task.overlap).title)
            if !task.check.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Check First")
                    Text(verbatim: task.check).font(.footnote.monospaced()).foregroundStyle(Ink.secondary)
                        .textSelection(.enabled)
                }
            }
            fact("Catch Up After the Computer Slept", task.catchUp ? String(localized: "On") : String(localized: "Off"))
        } header: {
            CardTitle("While it runs")
        }
    }

    private func fact(_ name: LocalizedStringKey, _ value: String) -> some View {
        LabeledContent(name) { Text(verbatim: value).textSelection(.enabled) }
    }

    /// Its profile, with the model and effort the task names.
    private func agent(_ task: ScheduledTask) -> String {
        let id = task.profile.isEmpty ? "claude" : task.profile
        let profile = host.agentProfiles?.first { $0.id == id }
        let model = host.modelLists[profile?.agent ?? id]?.first { $0.id == task.model }?.title ?? task.model
        return [profile?.title ?? AgentName.title(id), model, task.effort.isEmpty ? "" : EffortWords.name(task.effort)]
            .filter { !$0.isEmpty }.joined(separator: " · ")
    }

    // MARK: What can be done

    /// The page's one main action: to answer where a run asks, to stop the
    /// one that goes, else to run it now.
    @ViewBuilder private func action(_ task: ScheduledTask, _ book: TaskBook) -> some View {
        Group {
            if let way = asking(task) {
                MainAction("Open Its Conversation") { go(way) }.accessibilityIdentifier("task-answer")
            } else if task.running {
                MainAction("Stop Run", busy: book.orders[id] == "stop") { act("stop") }
                    .accessibilityIdentifier("task-stop")
            } else {
                MainAction("Run Now", busy: book.orders[id] == "run") { act("run") }
                    .accessibilityIdentifier("task-run")
            }
        }
        .disabled(!host.canInteract)
    }

    @ToolbarContentBuilder private func menu(_ task: ScheduledTask) -> some ToolbarContent {
        PageMenu {
            Section {
                Button("Edit…", systemImage: "pencil") { fleet.editTask(task, on: host) }
                    .accessibilityIdentifier("task-edit")
                Button("Duplicate", systemImage: "plus.square.on.square") { act("duplicate") }
                    .accessibilityIdentifier("task-duplicate")
                if asking(task) != nil {
                    Button("Stop Run", systemImage: "stop") { act("stop") }.accessibilityIdentifier("task-stop")
                }
            }
            .disabled(!host.canInteract)
            Section {
                Button("Delete…", systemImage: "trash", role: .destructive) { deleting = task }
                    .disabled(!host.canInteract).accessibilityIdentifier("task-delete-ask")
            }
        }
    }

    private func act(_ verb: String) {
        let place = fleet.tasksPlace
        let book = fleet.taskBook(host)
        let at = at
        Task {
            let answer = await book.act(verb, id, host.projectAnswer) {
                if verb == "run" { place.say(String(localized: "It starts in a moment."), about: at) }
            }
            switch answer {
            case .failure(let why)?: place.say(TaskWords.refusal(why.words), about: at)
            case .success(let told)?:
                // The copy is the one to go on with, where the person still looks at this one.
                if verb == "duplicate", let copy = told["task"]?["id"]?.string, place.chosen == at {
                    place.chosen = TaskAt(computer: host.id, id: copy)
                }
            case nil: break
            }
        }
    }

    private func delete(_ task: ScheduledTask) {
        let place = fleet.tasksPlace
        let book = fleet.taskBook(host)
        let at = at
        let draft = fleet.taskDraft
        Task {
            switch await book.act("remove", task.id, host.projectAnswer) {
            case .failure(let why)?: place.say(TaskWords.refusal(why.words), about: at)
            case .success?:
                // What was written to change it has nothing left to change.
                if draft.computer == host.id, draft.editing == task.id { draft.end() }
                if place.chosen == at {
                    place.chosen = nil
                    place.column = .sidebar
                }
            case nil: break
            }
        }
    }

    // MARK: What a run left

    /// Where a run that asks can be answered.
    private func asking(_ task: ScheduledTask) -> Way? { task.asks ? task.last.flatMap(way) : nil }

    private func way(_ run: TaskRun) -> Way? {
        let terminal = TerminalID(run.terminal)
        if run.terminal > 0, host.terminals[terminal] != nil { return .tab(terminal) }
        if !run.session.isEmpty,
            let talk = host.conversations.rows?.first(where: { $0.agent == run.agent && $0.id == run.session })
        {
            return .talk(talk)
        }
        return run.workspace.isEmpty
            ? nil : host.projects.row(of: run.workspace).map(Way.workspace)
    }

    private func go(_ way: Way) {
        let place = fleet.tasksPlace
        let at = at
        switch way {
        case .tab(let terminal): fleet.select(host, terminal)
        case .talk(let talk): fleet.resume(talk, on: host, chat: true) { place.say($0, about: at) }
        case .workspace(let row): fleet.open(row, on: host)
        }
    }
}

/// One run: how it ended, when, and how long it took; under them what its
/// agent said last, and what else there is to say of it. It leads to what it
/// left. Where nothing is left it unfolds all that was said.
private struct RunLine: View {
    let run: TaskRun
    let when: String
    /// The way to what it left; nil where that is gone.
    let go: (() -> Void)?
    /// A line of it is longer than its room.
    @State private var cut = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1

    private var place: TasksPlace { fleet.tasksPlace }
    private var side: CGFloat { 18 * min(scale, 1.5) }
    private var open: Bool { go == nil && place.unfolded == run.id }
    /// More was said than its line has room for.
    private var unfolds: Bool {
        go == nil && (open || cut || run.answer.count > 384 || run.answer.contains(where: \.isNewline))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Button {
                if let go { return go() }
                withAnimation(.snappy) { place.unfolded = open ? nil : run.id }
            } label: {
                face
            }
            .buttonStyle(.plain)
            .allowsHitTesting(go != nil || unfolds)
            .accessibilityRemoveTraits(go == nil && !unfolds ? .isButton : [])
            .accessibilityIdentifier("task-run-" + run.id)
            if open && !run.answer.isEmpty {
                ChatMarkdownView(blocks: ChatMarkdown.blocks(ChatVisual.without(run.answer))).textSelection(.enabled)
                    .padding(.leading, side + 10)
            }
        }
    }

    private var face: some View {
        let took = TaskWords.took(run)
        let lines = TaskWords.lines(run)
        // Half of the words' height: the sign stands in their middle.
        let half = 6 * scale
        return HStack(alignment: .firstTextBaseline, spacing: 10) {
            StatusGlyph(state: TaskWords.sign(run.end), size: side)
                .alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + half }
            VStack(alignment: .leading, spacing: 2) {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 10) {
                        Text(verbatim: when)
                        Spacer(minLength: 0)
                        Text(verbatim: took).foregroundStyle(Ink.secondary).monospacedDigit()
                    }
                    .lineLimit(1)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: when)
                        Text(verbatim: took).foregroundStyle(Ink.secondary).monospacedDigit()
                    }
                }
                ForEach(lines.indices, id: \.self) { at in
                    let (words, about) = lines[at]
                    // Open, what was said stands under it whole.
                    if about || !open {
                        Text(verbatim: words).font(.footnote)
                            .lineLimit(open ? nil : (about ? 3 : 2) * (type.isAccessibilitySize ? 2 : 1))
                            .foregroundStyle(about && run.byPlan ? Ink.waitingText : Ink.secondary)
                    }
                }
            }
            .onPreferenceChange(Text.LayoutKey.self) { [$cut] shown in
                $cut.wrappedValue = shown.contains { $0.layout.isTruncated }
            }
            // Its room is there in each run: the times stand under each other.
            WaySign(name: go != nil ? "chevron.right" : open ? "chevron.up" : "chevron.down")
                .opacity(go != nil || unfolds ? 1 : 0)
        }
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(
            Text(
                verbatim: ([TaskWords.end(run.end), when, took == TaskWords.end(run.end) ? "" : took]
                    + lines.map(\.words)).filter { !$0.isEmpty }.joined(separator: ", "))
        )
        .accessibilityValue(
            !unfolds
                ? Text(verbatim: "")
                : open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
    }
}
