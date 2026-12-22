import MoonshipBridge
import SwiftUI

/// A scheduled task's form as it is being filled in (0.30). The fleet keeps
/// it, so that it stays through a turn of the screen, the fold and unfold
/// of a Duo, a call and the app's time in the background, and while its
/// sheet is closed: New Task, or Edit of the same task, brings it back. It
/// is kept on the phone too, for when the system ends the app meanwhile.
@MainActor @Observable
final class TaskDraft {
    /// A form as it was written, and what it was begun from.
    struct Kept: Codable, Equatable {
        /// Which form it is while the app runs: an answer finds it by this,
        /// in front or aside.
        var id = UUID()
        var computer: UUID
        /// The task it edits, what its computer said it was, and how many
        /// files go with its words; nil for a new task.
        var editing: String?
        var seen = ""
        var files = 0
        /// The form as it began: the task's own, or a new one's.
        var start, form: TaskForm
        /// A new task that was sent, until its computer answers: it may be
        /// made all the same.
        var sent: Sent?

        private enum CodingKeys: String, CodingKey { case computer, editing, seen, files, start, form, sent }

        /// Something was written or chosen since it began.
        var changed: Bool { editing == nil ? form != start : !form.changes(from: start).isEmpty }
    }
    /// What a new task was sent as, and the tasks its computer had then.
    struct Sent: Codable, Equatable {
        let name, words: String
        let known: Set<String>

        /// The task it became, where the computer made it.
        func made(in tasks: [ScheduledTask]) -> ScheduledTask? {
            tasks.first { !known.contains($0.id) && $0.name == name && $0.words == words }
        }
    }
    private static let key = "task-draft"
    /// As many as are kept while others are written.
    private static let most = 8

    @ObservationIgnored private let store: UserDefaults
    /// Its sheet is open.
    var open = false
    private var now: Kept? { didSet { keep() } }
    /// Those left when another was begun, the last one first.
    @ObservationIgnored private var aside = [Kept]()
    /// It was sent, or let go: what still shows of it is not kept.
    @ObservationIgnored private var over = false
    /// Those on their way to their computers, and why others were not made
    /// or saved.
    private var going = Set<UUID>()
    private var refusals = [UUID: String]()
    /// What was written before is back: said once at its top.
    private(set) var back = false
    /// A repeated message's chat, until the computer's conversations tell
    /// which conversation its Terminal holds.
    var held: (agent: String, terminal: TerminalID)?

    var form: TaskForm {
        get { now?.form ?? TaskForm(today: "", project: "") }
        set { now?.form = newValue }
    }
    /// The form as it began.
    var start: TaskForm { now?.start ?? form }
    var computer: UUID? { now?.computer }
    var editing: String? { now?.editing }
    var files: Int { now?.files ?? 0 }
    var changed: Bool { !over && now?.changed == true }
    var sending: Bool { now.map { going.contains($0.id) } ?? false }
    /// Why it was not made or saved.
    var refused: String? {
        get { now.flatMap { refusals[$0.id] } }
        set { if let now { refusals[now.id] = newValue } }
    }

    init(store: UserDefaults = .standard) {
        self.store = store
        guard let data = store.data(forKey: Self.key) else { return }
        // One alone is of before several were kept.
        aside =
            (try? JSONDecoder().decode([Kept].self, from: data))
            ?? (try? JSONDecoder().decode(Kept.self, from: data)).map { [$0] } ?? []
    }

    /// Kept while something is written in it; gone once it is not.
    private func keep() {
        let all = (changed ? [now].compactMap { $0 } : []) + aside
        guard !all.isEmpty, let data = try? JSONEncoder().encode(Array(all.prefix(Self.most)))
        else { return store.removeObject(forKey: Self.key) }
        store.set(data, forKey: Self.key)
    }

    /// Begins a form. One with something written in it waits aside.
    func begin(on computer: UUID, form: TaskForm, editing task: ScheduledTask? = nil) {
        putAside()
        show(
            Kept(
                computer: computer, editing: task?.id, seen: task?.edited ?? "", files: task?.files ?? 0, start: form,
                form: form))
    }

    /// The last form left that is wanted, as it was left, on its way or with
    /// why it was refused; whether there was one.
    func resume(_ wanted: (Kept) -> Bool) -> Bool {
        putAside()
        guard let at = aside.firstIndex(where: wanted) else { return false }
        show(aside.remove(at: at))
        back = !sending
        return true
    }

    private func putAside() {
        if changed, let now { aside.insert(now, at: 0) }
        over = true
    }

    private func show(_ kept: Kept) {
        over = false
        back = false
        held = nil
        now = kept
    }

    /// Changes one form, wherever it is kept by now.
    private func update(_ id: UUID, _ change: (inout Kept) -> Void) {
        if var kept = now, kept.id == id {
            change(&kept)
            now = kept
        } else if let at = aside.firstIndex(where: { $0.id == id }) {
            change(&aside[at])
            keep()
        }
    }

    /// On another computer: its projects, profiles and conversations are its
    /// own; what was written stays.
    func move(to computer: UUID, project: String, profile: String?) {
        guard var kept = now else { return }
        kept.computer = computer
        kept.sent = nil
        kept.form.project = project
        kept.form.branch = ""
        kept.form.talk = nil
        kept.form.model = ""
        kept.form.effort = ""
        if let profile { kept.form.profile = profile }
        now = kept
    }

    /// How often it runs. A once is for the day its time comes next on the
    /// computer's clock; a task that was one already has its own.
    func take(_ kind: TaskForm.Kind, by book: TaskBook?) {
        var form = form
        if kind != form.kind, start.kind != .once {
            form.date = kind == .once ? book?.day(ofNext: form.at) ?? start.date : start.date
        }
        form.kind = kind
        self.form = form
    }

    /// The time of day it runs at. The day of a once goes with it, where no
    /// later one was chosen: else it would be left at a time gone by.
    func take(at time: String, by book: TaskBook?) {
        var form = form
        if form.kind == .once, let book, form.date <= book.day(ofNext: form.at) {
            form.date = book.day(ofNext: time)
        }
        form.at = time
        self.form = form
    }

    /// The project a new form begins in, where the computer told its
    /// projects only after it was begun.
    func begin(in project: String) {
        guard var kept = now, kept.editing == nil, kept.start.project.isEmpty, kept.form.project.isEmpty else { return }
        kept.start.project = project
        kept.form.project = project
        now = kept
    }

    /// Cancel, or a task made or saved: what was written goes.
    func end() {
        refused = nil
        open = false
        over = true
        back = false
        held = nil
        keep()
    }

    /// Sends the form: the id of the task made or saved, nil where it was
    /// not. What was written stays until its computer has it. Where no
    /// answer came, its tasks are read again: one that is there now was
    /// made, and is not made twice.
    func send(_ book: TaskBook, _ ask: TaskBook.Ask) async -> String? {
        guard !over, !sending, let first = now else { return nil }
        going.insert(first.id)
        refused = nil
        let (id, why) = first.editing == nil ? await add(first, book, ask) : await edit(first, book, ask)
        going.remove(first.id)
        // Another may be written by now: this answer is not its.
        if id == nil {
            refusals[first.id] = why
        } else if now?.id == first.id {
            end()
        } else {
            aside.removeAll { $0.id == first.id }
            keep()
        }
        return id
    }

    private func add(_ kept: Kept, _ book: TaskBook, _ ask: TaskBook.Ask) async -> (String?, String?) {
        let silent = String(localized: "The computer did not answer. Try again.")
        var known = Set(book.tasks.map(\.id))
        if let sent = kept.sent {
            guard await book.read(ask) else { return (nil, silent) }
            known = sent.known
            if let task = sent.made(in: book.tasks) {
                // It was made. What was changed here since goes to it.
                let there = TaskForm(task, today: book.today)
                if kept.form.changes(from: there).isEmpty { return (task.id, nil) }
                if case .failure(let why) = await ask(kept.form.edit(task.id, seen: task.edited, from: there)) {
                    return (nil, TaskWords.refusal(why.words))
                }
                await book.read(ask)
                return (task.id, nil)
            }
        } else if book.tasks.isEmpty {
            // Its tasks are to be known, so that the one made is told apart.
            guard await book.read(ask) else { return (nil, silent) }
            known = Set(book.tasks.map(\.id))
        }
        let sent = Sent(name: kept.form.kept, words: kept.form.words, known: known)
        update(kept.id) { $0.sent = sent }
        switch await ask(kept.form.add) {
        case .success(let answer):
            await book.read(ask)
            return (answer["task"]?["id"]?.string ?? "", nil)
        case .failure(let why):
            if !why.unanswered {
                update(kept.id) { $0.sent = nil }
                return (nil, TaskWords.refusal(why.words))
            }
            guard await book.read(ask), let task = sent.made(in: book.tasks) else { return (nil, silent) }
            return (task.id, nil)
        }
    }

    private func edit(_ kept: Kept, _ book: TaskBook, _ ask: TaskBook.Ask) async -> (String?, String?) {
        guard let id = kept.editing else { return (nil, nil) }
        let answer = await ask(kept.form.edit(id, seen: kept.seen, from: kept.start))
        let here = await book.read(ask)
        guard case .failure(let why) = answer else { return (id, nil) }
        guard here, let task = book.task(id) else { return (nil, TaskWords.refusal(why.words)) }
        let fresh = TaskForm(task, today: book.today)
        // It says so already: this change arrived, or the same was made there.
        if kept.form.changes(from: fresh).isEmpty { return (id, nil) }
        // Changed elsewhere: the task as it is now, with what was written
        // here kept.
        if why.words == "Changed elsewhere: the form shows the task as it is now." {
            update(kept.id) {
                $0.form = kept.form.rebased(from: kept.start, onto: fresh)
                $0.start = fresh
                $0.seen = task.edited
                $0.files = task.files
            }
        }
        return (nil, TaskWords.refusal(why.words))
    }
}

extension Fleet {
    /// New Task: what was written for one before and left, else a new form
    /// on `host`, in the first of its projects.
    func newTask(on host: Computer) {
        let draft = taskDraft
        let reached = Set(computers.filter(\.online).map(\.id))
        let known = Set(computers.map(\.id))
        if draft.resume({ $0.editing == nil && (reached.contains($0.computer) || !known.contains($0.computer)) }) {
            // Its computer was removed: what was written goes on here.
            if draft.computer.map(known.contains) != true { moveTask(to: host) }
        } else {
            draft.begin(on: host.id, form: blankTask(on: host))
        }
        draft.open = true
    }

    /// Edit: the form of `task` as its computer told it; what was written
    /// in it before and left, where it is the same task.
    func editTask(_ task: ScheduledTask, on host: Computer) {
        let draft = taskDraft
        if !draft.resume({ $0.editing == task.id && $0.computer == host.id }) {
            draft.begin(on: host.id, form: TaskForm(task, today: taskBook(host).today), editing: task)
        }
        draft.open = true
    }

    /// "Repeat This…" of a message the person said in a chat: the form with
    /// its words, its profile, and the conversation its Terminal holds,
    /// once the computer tells which that is; over the Tasks place.
    func repeatAsTask(_ words: String, on host: Computer, terminal: TerminalID, agent: String) {
        var form = blankTask(on: host)
        form.words = words
        let own = host.layout.profiles[terminal].flatMap { id in
            host.agentProfiles?.first { $0.id == id && AgentName.chatName($0.agent) == agent }
        }
        let plain = host.agentProfiles?.first { AgentName.chatName($0.agent) == agent && $0.slug.isEmpty }
        if let profile = own ?? plain { form.profile = profile.id }
        form.inConversation = true
        let draft = taskDraft
        draft.begin(on: host.id, form: blankTask(on: host))
        draft.form = form
        draft.held = (agent, terminal)
        draft.open = true
        panel = nil
        tasksPlace.column = .sidebar
        homeTab = .tasks
        host.conversations.read(on: host)
    }

    /// The form goes on, on another computer.
    func moveTask(to host: Computer) {
        let kept = (host.agentProfiles ?? []).contains { $0.id == taskDraft.form.profile }
        taskDraft.move(
            to: host.id, project: host.projects.groups.first?.primary?.root ?? "",
            profile: kept ? nil : host.agentProfiles?.first { !$0.hidden && host.canChat($0.agent) }?.id ?? "claude")
    }

    /// The book of a computer's tasks, made where there is none yet.
    func taskBook(_ host: Computer) -> TaskBook {
        if let book = taskBooks[host.id] { return book }
        let book = TaskBook()
        taskBooks[host.id] = book
        return book
    }

    /// A new task as the window's form begins it, on the computer's day:
    /// its first project, and the profile of Claude Code where that can be
    /// a chat there, else the first that can.
    private func blankTask(on host: Computer) -> TaskForm {
        let project = host.projects.groups.first?.primary?.root ?? ""
        var form = TaskForm(today: taskBook(host).today, project: project)
        let chats = (host.agentProfiles ?? []).filter { !$0.hidden && host.canChat($0.agent) }
        let profile = chats.first(where: { $0.id == "claude" }) ?? chats.first
        if let profile { form.profile = profile.id }
        return form
    }
}

/// The form of a scheduled task, New Task and Edit: what, when, where and
/// who; then, lower, what a run does when things go otherwise. Its times are
/// the computer's clock's.
struct TaskFormSheet: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var picking = false
    @State private var discarding = false
    /// Asked once more: the schedule has no run to come.
    @State private var never = false
    /// The schedule is read before the form goes.
    @State private var reading = false
    @State private var preview: Preview?
    /// What the chosen conversation has now, for the line under it.
    /// `of`: the conversation it was asked of.
    @State private var talk: (of: TaskForm.Talk, now: TaskConversationNow?)?
    @FocusState private var typing: Field?

    private enum Field { case name, words }

    /// What a computer says of a schedule, and which of both it was.
    struct Preview: Equatable {
        enum Told: Equatable {
            case ready(TaskSchedule)
            case refused(String)
        }
        let line: String
        let computer: UUID?
        let told: Told
    }

    private var draft: TaskDraft { fleet.taskDraft }
    private var hosts: [Computer] { fleet.computers.filter { $0.online && $0.profile.mode == .moonship } }
    private var host: Computer? { fleet.computers.first { $0.id == draft.computer } }
    private var book: TaskBook? { host.flatMap { fleet.taskBooks[$0.id] } }
    private var zone: Int { book?.zone ?? TimeZone.current.secondsFromGMT() }
    /// What was told of the schedule as it stands, by the computer it is for.
    private var foreseen: Preview? {
        preview.flatMap { $0.line == draft.form.line && $0.computer == draft.computer ? $0 : nil }
    }
    private var profile: AgentProfile? { host?.agentProfiles?.first { $0.id == draft.form.profile } }
    private var projects: [Projects.Group] { host?.projects.groups.filter { $0.primary != nil } ?? [] }
    /// Its folder is no Git repository: each run works in it.
    private var plain: Bool {
        if let project = projects.compactMap(\.primary).first(where: { $0.root == draft.form.project }) {
            return !project.isGit
        }
        guard let id = draft.editing, let task = book?.task(id), case .workspace(let folder, _) = task.place else {
            return false
        }
        return task.notInGit && folder == draft.form.project
    }

    var body: some View {
        NavigationStack {
            ScrollViewReader { scroll in
                Form {
                    top
                    says
                    when
                    place
                    manners
                }
                .labeledContentStyle(ValueRow())
                .disabled(draft.sending || reading)
                .onChange(of: draft.refused) { _, refused in
                    if refused != nil { withAnimation { scroll.scrollTo("refused", anchor: .top) } }
                }
            }
            .navigationTitle(draft.editing == nil ? Text("New Task") : Text("Edit Task"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", systemImage: "xmark") {
                        if draft.changed { discarding = true } else { draft.end() }
                    }
                    .disabled(draft.sending).accessibilityIdentifier("task-form-cancel")
                    .askBeside(
                        draft.editing == nil ? Text("Discard what you wrote?") : Text("Discard your edits?"),
                        isPresented: $discarding
                    ) {
                        Button("Discard", role: .destructive) { draft.end() }.accessibilityIdentifier(
                            "task-form-discard")
                    }
                }
                ToolbarItem(placement: .confirmationAction) { confirm }
            }
        }
        .sheetGround(theme.raisedSheet)
        // A swipe down leaves what was written as it is; not while it goes.
        .interactiveDismissDisabled(draft.sending || reading)
        .tint(.primary)
        .alert("It does not run again", isPresented: $never) {
            Button {
                send()
            } label: {
                draft.editing == nil ? Text("Make Task") : Text("Save")
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("No run of it is ahead: it would go only when you press Run Now.")
        }
        .sheet(isPresented: $picking) {
            if let host {
                StartPicker(
                    computer: host,
                    agent: Binding(get: { draft.form.profile }, set: { draft.form.profile = $0 }),
                    model: Binding(get: { chosenModel }, set: { choose($0) }))
            }
        }
        .task(id: PreviewAsk(computer: draft.computer, reached: host?.canInteract == true, line: draft.form.line)) {
            await foresee()
        }
        .task(
            id: Asked(of: draft.form.inConversation ? draft.form.talk : nil, reached: host?.canInteract == true)
        ) {
            await readTalk()
        }
        .task(id: Asked(of: draft.computer, reached: host?.canInteract == true)) {
            guard let host, host.canInteract else { return }
            if fleet.taskBooks[host.id] == nil || book?.now == 0 { await fleet.taskBook(host).read(host) }
            if host.conversations.rows == nil || draft.held != nil { host.conversations.read(on: host) }
        }
        .onChange(of: host?.conversations.reading) { _, _ in hold() }
        .onChange(of: projects.first?.primary?.root, initial: true) { _, root in if let root { draft.begin(in: root) } }
        .onAppear { hold() }
        .accessibilityIdentifier("task-form")
    }

    @ViewBuilder private var confirm: some View {
        if draft.sending || reading {
            ProgressView().accessibilityLabel(draft.editing == nil ? Text("Making…") : Text("Saving…"))
        } else {
            Button(action: save) {
                Label {
                    draft.editing == nil ? Text("Make Task") : Text("Save")
                } icon: {
                    Image(systemName: "checkmark")
                }
            }
            .tint(Brand.blue)
            .disabled(host?.canInteract != true || book?.older == true)
            .accessibilityIdentifier("task-form-save")
        }
    }

    // MARK: Sections

    @ViewBuilder private var top: some View {
        let older = book?.older == true
        let away = host.map { !$0.online } ?? false
        if draft.refused != nil || draft.back || older || away {
            Section {
                if let refused = draft.refused {
                    Text(verbatim: refused).foregroundStyle(Ink.failedText).id("refused")
                        .accessibilityIdentifier("task-form-refused")
                }
                if let host, away {
                    LabeledContent {
                        if host.state == .dialing {
                            ProgressView()
                        } else {
                            Button("Connect") { host.connect() }.foregroundStyle(Brand.blue)
                        }
                    } label: {
                        Text("\(fleet.computerName(host)) is offline")
                    }
                } else if older {
                    Text("Update Moonship there to schedule tasks on it.").foregroundStyle(Ink.waitingText)
                }
                if draft.back {
                    Text("What you wrote before is back, as you left it. Cancel lets it go.")
                        .foregroundStyle(Ink.secondary)
                }
            }
            .font(.subheadline)
        }
    }

    private var says: some View {
        Section {
            TextField(
                "Name", text: Binding(get: { draft.form.name }, set: { draft.form.name = $0 }),
                prompt: Text("Name").foregroundStyle(Ink.tertiary)
            )
            .focused($typing, equals: .name).submitLabel(.next).onSubmit { typing = .words }
            .accessibilityIdentifier("task-form-name")
            TextField(
                "What to say to the agent", text: Binding(get: { draft.form.words }, set: { draft.form.words = $0 }),
                prompt: Text("What to say to the agent").foregroundStyle(Ink.tertiary), axis: .vertical
            )
            .focused($typing, equals: .words)
            .lineLimit(3...8)
            .accessibilityIdentifier("task-form-words")
        } footer: {
            // A phone names no file of the computer: those it has stay.
            if draft.editing != nil, draft.files > 0 {
                (draft.files == 1
                    ? Text("This task has 1 file. Files can be changed on the computer only.")
                    : Text("This task has \(draft.files) files. Files can be changed on the computer only."))
                    .foregroundStyle(Ink.secondary)
            }
        }
    }

    private var when: some View {
        Section {
            Picker("How Often", selection: Binding(get: { draft.form.kind }, set: { draft.take($0, by: book) })) {
                ForEach(TaskForm.Kind.allCases, id: \.self) { kind in Text(Self.kindTitle(kind)).tag(kind) }
            }
            .accessibilityIdentifier("task-form-kind")
            switch draft.form.kind {
            case .once:
                DatePicker("Date", selection: dateBinding, displayedComponents: .date)
                    .accessibilityIdentifier("task-form-date")
                time
            case .every:
                HStack(spacing: 10) {
                    Text("Every")
                    Spacer(minLength: 8)
                    TextField("Every", text: everyBinding, prompt: Text(verbatim: "1").foregroundStyle(Ink.tertiary))
                        .keyboardType(.numberPad).multilineTextAlignment(.trailing).frame(maxWidth: 80)
                        .accessibilityIdentifier("task-form-every")
                    Picker("Every", selection: Binding(get: { draft.form.unit }, set: { draft.form.unit = $0 })) {
                        Text("Minutes").tag(TaskForm.Unit.minutes)
                        Text("Hours").tag(TaskForm.Unit.hours)
                    }
                    .pickerStyle(.segmented).fixedSize().labelsHidden()
                    .accessibilityLabel(Text("Every"))
                }
            case .daily, .weekdays:
                time
            case .weekly:
                days
                time
            case .monthly:
                Picker("Day of the Month", selection: Binding(get: { draft.form.day }, set: { draft.form.day = $0 })) {
                    ForEach(1...31, id: \.self) { day in Text(verbatim: String(day)).tag(day) }
                }
                .accessibilityIdentifier("task-form-day")
                time
            case .cron:
                LabeledContent("Cron Line") {
                    TextField(
                        "Cron Line", text: Binding(get: { draft.form.cron }, set: { draft.form.cron = $0 }),
                        prompt: Text(verbatim: "0 9 * * 1-5").foregroundStyle(Ink.tertiary)
                    )
                    .font(.body.monospaced()).literalInput()
                    .accessibilityIdentifier("task-form-cron")
                }
                .labeledContentStyle(FieldRow())
            }
            next
        } footer: {
            if let host, let apart = TaskTime.apart(zone, name: fleet.computerName(host)) {
                Text(verbatim: apart).foregroundStyle(Ink.secondary)
            }
        }
    }

    static func kindTitle(_ kind: TaskForm.Kind) -> LocalizedStringKey {
        switch kind {
        case .once: "Once"
        case .every: "Every Few Minutes or Hours"
        case .daily: "Every Day"
        case .weekdays: "Weekdays"
        case .weekly: "Weekly, on Chosen Days"
        case .monthly: "Monthly"
        case .cron: "As a Cron Line Says"
        }
    }

    private var time: some View {
        DatePicker("Time", selection: timeBinding, displayedComponents: .hourAndMinute)
            .accessibilityIdentifier("task-form-time")
    }

    /// The days of the week to choose, Monday first, as the window's: a week
    /// on one line, or in lines where its letters are too large for that.
    private var days: some View {
        var words = Calendar(identifier: .gregorian)
        words.locale = Locale(identifier: Bundle.main.preferredLocalizations.first ?? "en")
        let short = words.shortStandaloneWeekdaySymbols
        let whole = words.standaloneWeekdaySymbols
        let week = ForEach([1, 2, 3, 4, 5, 6, 0], id: \.self) { day in
            let on = draft.form.days & (1 << day) != 0
            Button {
                draft.form.days ^= 1 << day
            } label: {
                Text(verbatim: day < short.count ? short[day] : String(day))
                    .font(.subheadline.weight(on ? .semibold : .regular)).fixedSize()
                    .padding(.horizontal, 4).frame(minWidth: 38, maxWidth: .infinity, minHeight: 34)
                    .foregroundStyle(on ? Ink.buttonLabel : Color.primary)
                    .background(on ? Ink.button : Ink.chip, in: .capsule)
                    .padding(.vertical, 5).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(verbatim: day < whole.count ? whole[day] : String(day)))
            .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
            .accessibilityIdentifier("task-form-day-\(day)")
        }
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: 4) { week }
            ChipFlow(spacing: 4) { week.fixedSize() }
        }
        .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Days"))
    }

    /// When it runs next, as the computer reads the schedule; of a cron
    /// line the runs after it too, as they show whether it says what was
    /// meant. Until a change is read, what stood there stays, pale.
    @ViewBuilder private var next: some View {
        Group {
            switch preview?.told {
            case .refused(let why)?:
                Text(verbatim: TaskWords.refusal(why)).font(.subheadline).foregroundStyle(Ink.failedText)
                    .accessibilityIdentifier("task-form-when-refused")
            case .ready(let schedule)? where schedule.next.isEmpty:
                Text("It does not run again.").foregroundStyle(Ink.waitingText)
                    .accessibilityIdentifier("task-form-never")
            case .ready(let schedule)?:
                let now = book?.clock ?? Date.now.timeIntervalSince1970
                LabeledContent("Next") {
                    VStack(alignment: .trailing, spacing: 3) {
                        ForEach(
                            Array(schedule.next.prefix(draft.form.kind == .cron ? 3 : 1).enumerated()), id: \.offset
                        ) {
                            Text(verbatim: TaskTime.said($0.element, now: now, zone: zone))
                        }
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("task-form-next")
            case nil:
                LabeledContent("Next") {
                    host?.canInteract == true ? Text("Reading…") : Text("Offline")
                }
            }
        }
        .opacity(preview == nil || foreseen != nil ? 1 : 0.4)
    }

    private var place: some View {
        Section {
            if draft.editing == nil, hosts.count > 1 || host == nil {
                Picker(
                    "Computer",
                    selection: Binding(
                        get: { draft.computer },
                        set: { id in
                            guard id != draft.computer, let other = hosts.first(where: { $0.id == id }) else { return }
                            fleet.moveTask(to: other)
                        })
                ) {
                    if let host, !host.online { Text(verbatim: fleet.computerName(host)).tag(UUID?.some(host.id)) }
                    ForEach(hosts) { other in Text(verbatim: fleet.computerName(other)).tag(UUID?.some(other.id)) }
                }
                .accessibilityIdentifier("task-form-computer")
            }
            Picker(
                "Where",
                selection: Binding(get: { draft.form.inConversation }, set: { draft.form.inConversation = $0 })
            ) {
                (plain ? Text("The Folder Itself") : Text("New Workspace")).tag(false)
                Text("One Conversation").tag(true)
            }
            .accessibilityIdentifier("task-form-where")
            if draft.form.inConversation {
                conversation
            } else {
                project
                if !plain {
                    LabeledContent("Branch") {
                        TextField(
                            "Branch", text: Binding(get: { draft.form.branch }, set: { draft.form.branch = $0 }),
                            prompt: Text("The usual one").foregroundStyle(Ink.tertiary)
                        )
                        .literalInput()
                        .accessibilityIdentifier("task-form-branch")
                    }
                    .labeledContentStyle(FieldRow())
                }
                agent
                Picker("Permission", selection: Binding(get: { draft.form.may }, set: { draft.form.may = $0 })) {
                    ForEach(TaskForm.mays, id: \.self) { may in Text(verbatim: TaskWords.mode(may).title).tag(may) }
                }
                .accessibilityIdentifier("task-form-may")
            }
        } footer: {
            VStack(alignment: .leading, spacing: 6) {
                if draft.form.inConversation {
                    if let chosen = draft.form.talk {
                        let told = talk?.of == chosen ? talk : nil
                        let runs = TaskWords.runsWith(told?.now, asked: told != nil)
                        Text(verbatim: runs.words).foregroundStyle(runs.ink)
                    } else {
                        Text("Each run adds a message to it.")
                    }
                } else {
                    let full = draft.form.may == "full"
                    let about = Text(verbatim: TaskWords.mode(draft.form.may).about)
                    if full { about.foregroundStyle(Ink.waitingText) } else { about }
                    // Why its runs cannot start so, as the computer said it
                    // of the task as it is.
                    if let id = draft.editing, let task = book?.task(id), !task.barred.isEmpty,
                        draft.form.may == draft.start.may, draft.form.profile == draft.start.profile
                    {
                        Text(verbatim: ChatWords.sentences(task.barred)).foregroundStyle(Ink.waitingText)
                    }
                    if plain {
                        Text("This folder is not in Git: each run works on your only copy.").foregroundStyle(
                            Ink.waitingText)
                    }
                }
            }
            .foregroundStyle(Ink.secondary)
        }
    }

    @ViewBuilder private var project: some View {
        let chosen = draft.form.project
        let folder = (chosen as NSString).lastPathComponent
        if projects.isEmpty {
            LabeledContent("Project") {
                chosen.isEmpty ? Text("Open a folder there first") : Text(verbatim: folder)
            }
        } else {
            Picker("Project", selection: Binding(get: { chosen }, set: { draft.form.project = $0 })) {
                if chosen.isEmpty {
                    Text("Choose a Project").tag("")
                } else if !projects.contains(where: { $0.primary?.root == chosen }) {
                    Text(verbatim: folder).tag(chosen)
                }
                ForEach(projects) { group in
                    if let root = group.primary?.root, let host {
                        Text(verbatim: host.projects.projectName(group)).tag(root)
                    }
                }
            }
            .accessibilityIdentifier("task-form-project")
        }
    }

    @ViewBuilder private var conversation: some View {
        let rows = (host?.conversations.rows ?? []).filter(\.chat).prefix(40)
        let talks = rows.map { TaskForm.Talk(agent: $0.agent, id: $0.id, title: $0.title) }
        if talks.isEmpty, draft.form.talk == nil {
            LabeledContent("Conversation") {
                host?.conversations.rows == nil ? Text("Reading…") : Text("No conversation there goes on as a chat")
            }
        } else {
            Picker("Conversation", selection: Binding(get: { draft.form.talk }, set: { draft.form.talk = $0 })) {
                if let talk = draft.form.talk, !talks.contains(where: { $0.agent == talk.agent && $0.id == talk.id }) {
                    Text(verbatim: Self.title(talk)).tag(Optional(talk))
                }
                if draft.form.talk == nil { Text("Choose a Conversation").tag(TaskForm.Talk?.none) }
                ForEach(talks, id: \.self) { talk in Text(verbatim: Self.title(talk)).tag(Optional(talk)) }
            }
            // Titles are long: a list to read them in.
            .pickerStyle(.navigationLink)
            .accessibilityIdentifier("task-form-conversation")
        }
    }

    /// "Review · Codex", as the window's menu names a conversation.
    private static func title(_ talk: TaskForm.Talk) -> String {
        let title = talk.title.isEmpty ? String(localized: "Untitled") : talk.title
        return title + " · " + AgentName.title(talk.agent)
    }

    /// The profile that starts as a chat, with its model and effort.
    private var agent: some View {
        let words = StartChip.words(
            profile: profile, agent: draft.form.profile, chosen: chosenModel ?? own,
            models: host?.modelLists[profile?.agent ?? ""])
        let title = AgentName.title(profile?.agent ?? draft.form.profile)
        let value = [title, words.main == title ? "" : words.main, words.dim].filter { !$0.isEmpty }.joined(
            separator: " · ")
        return Button {
            typing = nil
            picking = true
        } label: {
            LabeledContent {
                HStack(spacing: 5) {
                    Text(verbatim: value).multilineTextAlignment(.trailing)
                    Image(systemName: "chevron.up.chevron.down").font(.footnote.weight(.medium)).accessibilityHidden(
                        true)
                }
                .foregroundStyle(Color.primary)
            } label: {
                Text("Agent")
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(host?.agentProfiles == nil)
        // Labelled content reads as words alone, also in a button.
        .accessibilityAddTraits(.isButton)
        .accessibilityIdentifier("task-form-agent")
    }

    private var own: ModelSelection { profile.map { AgentStarts.own($0, models: true) } ?? ModelSelection() }

    /// The model the task names; nil for its profile's own.
    private var chosenModel: ModelSelection? {
        draft.form.model.isEmpty ? nil : ModelSelection(id: draft.form.model, effort: draft.form.effort)
    }

    /// What the picker chose: the profile's own is no model of the task's.
    private func choose(_ chosen: ModelSelection?) {
        guard let chosen, chosen != own, !chosen.id.isEmpty else {
            draft.form.model = ""
            draft.form.effort = ""
            return
        }
        draft.form.model = chosen.id
        draft.form.effort = chosen.effort
    }

    private var manners: some View {
        Section {
            Picker("Time Limit", selection: Binding(get: { draft.form.limit }, set: { draft.form.limit = $0 })) {
                let offered =
                    TaskForm.limits.contains(draft.form.limit)
                    ? TaskForm.limits : (TaskForm.limits + [draft.form.limit]).sorted()
                ForEach(offered, id: \.self) { minutes in Text(verbatim: TaskWords.limit(minutes)).tag(minutes) }
            }
            .accessibilityIdentifier("task-form-limit")
            Picker(
                "If the Last Run Still Goes",
                selection: Binding(get: { draft.form.overlap }, set: { draft.form.overlap = $0 })
            ) {
                ForEach(TaskForm.overlaps, id: \.self) { way in Text(verbatim: TaskWords.overlap(way).title).tag(way) }
            }
            .accessibilityIdentifier("task-form-overlap")
            LabeledContent("Check First") {
                TextField(
                    "Check First", text: Binding(get: { draft.form.check }, set: { draft.form.check = $0 }),
                    prompt: Text("None").foregroundStyle(Ink.tertiary)
                )
                .font(draft.form.check.isEmpty ? .body : .body.monospaced())
                .literalInput()
                .accessibilityIdentifier("task-form-check")
            }
            .labeledContentStyle(FieldRow())
            Toggle(
                "Catch Up After Sleep", isOn: Binding(get: { draft.form.catchUp }, set: { draft.form.catchUp = $0 })
            )
            .toggleStyle(GreenSwitch())
            .accessibilityIdentifier("task-form-catch-up")
        } header: {
            CardTitle("While it runs")
        } footer: {
            Text("Check First is a command run in the project’s folder: the run goes only where it succeeds.")
                .foregroundStyle(Ink.secondary)
        }
    }

    // MARK: Values

    /// The computer's calendar on this phone's clock, as the pickers turn
    /// their days: the phone's own may count other years.
    private var calendar: Calendar { Calendar(identifier: .gregorian) }

    /// The form's times on a day of no clock change: a time of day is what
    /// the computer's clock reads, whatever this phone's zone is.
    private var timeBinding: Binding<Date> {
        Binding(
            get: {
                let parts = draft.form.at.split(separator: ":").compactMap { Int($0) }
                return calendar.date(
                    from: DateComponents(
                        year: 2026, month: 1, day: 1, hour: parts.first ?? 9, minute: parts.count > 1 ? parts[1] : 0))
                    ?? .now
            },
            set: { date in
                let parts = calendar.dateComponents([.hour, .minute], from: date)
                draft.take(at: String(format: "%02d:%02d", parts.hour ?? 9, parts.minute ?? 0), by: book)
            })
    }

    private var dateBinding: Binding<Date> {
        Binding(
            get: {
                let parts = draft.form.date.split(separator: "-").compactMap { Int($0) }
                guard parts.count == 3 else { return .now }
                return calendar.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2], hour: 12))
                    ?? .now
            },
            set: { date in
                let parts = calendar.dateComponents([.year, .month, .day], from: date)
                draft.form.date = TaskForm.day(year: parts.year ?? 2026, month: parts.month ?? 1, day: parts.day ?? 1)
            })
    }

    /// An interval's count as digits; none reads as nought, which the
    /// computer's words then say is too short.
    private var everyBinding: Binding<String> {
        Binding(
            get: { draft.form.every > 0 ? String(draft.form.every) : "" },
            set: { text in draft.form.every = Int(String(text.filter(\.isASCII).filter(\.isNumber).prefix(5))) ?? 0 })
    }

    // MARK: Asking

    private struct PreviewAsk: Equatable {
        let computer: UUID?
        let reached: Bool
        let line: String
    }

    /// The schedule as the computer reads it, asked once the person stops
    /// changing it for a moment, and again while no answer comes.
    private func foresee() async {
        guard host?.canInteract == true else { return }
        try? await Task.sleep(for: .milliseconds(350))
        while !Task.isCancelled {
            if await read(draft.form.line) != nil { return }
            try? await Task.sleep(for: .seconds(3))
        }
    }

    /// Asks what the computer says of a schedule; nil where it did not answer.
    @discardableResult
    private func read(_ line: String) async -> Preview? {
        if draft.form.kind == .weekly, draft.form.days == 0 {
            preview = Preview(line: line, computer: draft.computer, told: .refused(String(localized: "Choose a day.")))
            return preview
        }
        guard let host else { return nil }
        let told: Preview.Told
        switch await host.projectAnswer(["tasks", "when", line]) {
        case .success(let value):
            told =
                TaskSchedule(value).map(Preview.Told.ready)
                ?? .refused(String(localized: "Its answer could not be read."))
        case .failure(let why):
            if why.unanswered { return nil }
            told = .refused(why.words)
        }
        let found = Preview(line: line, computer: host.id, told: told)
        // One that comes late is of what was changed since.
        if line == draft.form.line, host.id == draft.computer { preview = found }
        return found
    }

    /// What the conversation chosen has now.
    private func readTalk() async {
        guard let host, host.canInteract, draft.form.inConversation, let chosen = draft.form.talk else { return }
        let answer = await host.projectAnswer(["tasks", "conversation", chosen.agent, chosen.id])
        guard !Task.isCancelled else { return }
        talk = (chosen, (try? answer.get()).flatMap(TaskConversationNow.init))
    }

    /// A repeated message's conversation, once the computer lists the one
    /// its chat's Terminal holds, where it can take a task's messages.
    private func hold() {
        guard let held = draft.held, let list = host?.conversations, let rows = list.rows, !list.reading else { return }
        draft.held = nil
        if let found = rows.first(where: { $0.terminal == held.terminal && $0.agent == held.agent && $0.chat }) {
            draft.form.talk = TaskForm.Talk(agent: found.agent, id: found.id, title: found.title)
        }
    }

    /// Why the form cannot go as it is, and where the person writes on.
    private var lack: (words: String, field: Field?)? {
        let form = draft.form
        if form.kept.isEmpty { return (ChatWords.sentences("Give the task a name."), .name) }
        if form.words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return (String(localized: "Say what the agent is to do."), .words)
        }
        if !form.wordsFit { return (ChatWords.sentences("The words are at most 16 KB."), .words) }
        if form.inConversation, form.talk == nil { return (String(localized: "Choose a conversation for it."), nil) }
        if !form.inConversation, form.project.isEmpty { return (String(localized: "Choose a project for it."), nil) }
        return nil
    }

    private func save() {
        guard host?.canInteract == true, !draft.sending, !reading else { return }
        // Nothing was changed: there is nothing to save.
        if draft.editing != nil, !draft.changed { return draft.end() }
        if let lack {
            draft.refused = lack.words
            typing = lack.field
            return
        }
        draft.refused = nil
        // A schedule with no run to come is asked about once more. One left
        // as it was in an edit is not.
        let line = draft.form.line
        guard draft.editing == nil || line != draft.start.line else { return send() }
        func go(_ known: Preview?) {
            if case .ready(let schedule)? = known?.told, schedule.next.isEmpty { never = true } else { send() }
        }
        if let foreseen { return go(foreseen) }
        reading = true
        Task {
            let known = await read(line)
            reading = false
            // Whether to let it go is asked by now: that is answered first.
            if !discarding { go(known) }
        }
    }

    private func send() {
        guard let host else { return }
        let book = fleet.taskBook(host)
        let place = fleet.tasksPlace
        let new = draft.editing == nil
        typing = nil
        Task {
            guard let id = await draft.send(book, host.projectAnswer) else { return }
            // Beside the list, the page of what was made; not under a form
            // that was opened since.
            if new, !id.isEmpty, !draft.open { place.chosen = TaskAt(computer: host.id, id: id) }
        }
    }
}
