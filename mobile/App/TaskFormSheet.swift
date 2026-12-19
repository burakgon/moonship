import MoonshipBridge
import SwiftUI

/// A scheduled task's form as it is being filled in (0.30). The fleet keeps
/// it, so that it stays through a turn of the screen, the fold and unfold
/// of a Duo, a call and the app's time in the background, and while its
/// sheet is closed: New Task, or Edit of the same task, brings it back. It
/// is kept on the phone too, for when the system ends the app meanwhile.
@MainActor @Observable
final class TaskDraft {
    /// What is kept of it on the phone.
    private struct Kept: Codable {
        let computer: UUID
        let editing: String?
        let seen: String
        let files: Int
        let start, form: TaskForm
    }
    private static let key = "task-draft"

    /// Its sheet is open.
    var open = false
    var computer: UUID?
    /// The task it edits, what its computer said it was, and how many
    /// files go with its words; nil for a new task.
    var editing: String?
    var seen = ""
    var files = 0
    /// The form as it began: the task's own, or a new one's.
    var start = TaskForm(today: "", project: "")
    var form = TaskForm(today: "", project: "") { didSet { keep() } }
    /// What was written before is back: said once at its top.
    var back = false
    var sending = false
    var refused: String?
    /// A repeated message's chat, until the computer's conversations tell
    /// which conversation its Terminal holds.
    var held: (agent: String, terminal: TerminalID)?

    /// Something was written or chosen since it began.
    var changed: Bool { editing == nil ? form != start : !form.changes(from: start).isEmpty }

    init() {
        guard let data = UserDefaults.standard.data(forKey: Self.key),
            let kept = try? JSONDecoder().decode(Kept.self, from: data)
        else { return }
        computer = kept.computer
        editing = kept.editing
        seen = kept.seen
        files = kept.files
        start = kept.start
        form = kept.form
    }

    /// Kept while something is written in it; gone once it is not.
    private func keep() {
        guard changed, let computer, let data = try? JSONEncoder().encode(
            Kept(computer: computer, editing: editing, seen: seen, files: files, start: start, form: form))
        else { return UserDefaults.standard.removeObject(forKey: Self.key) }
        UserDefaults.standard.set(data, forKey: Self.key)
    }

    func begin(on host: UUID, form: TaskForm, editing task: ScheduledTask? = nil) {
        computer = host
        editing = task?.id
        seen = task?.edited ?? ""
        files = task?.files ?? 0
        start = form
        self.form = form
        back = false
        sending = false
        refused = nil
        held = nil
    }

    /// Cancel, or a task made or saved: what was written goes.
    func end() {
        open = false
        editing = nil
        back = false
        refused = nil
        held = nil
        form = start
    }
}

extension Fleet {
    /// New Task: what was written for one before and left, else a new form
    /// on `host`, in the first of its projects.
    func newTask(on host: Computer) {
        let draft = taskDraft
        if draft.editing == nil, draft.changed, fleetHas(draft.computer) {
            draft.back = true
        } else {
            draft.begin(on: host.id, form: blankTask(on: host))
        }
        draft.open = true
    }

    /// Edit: the form of `task` as its computer told it; what was written
    /// in it before and left, where it is the same task.
    func editTask(_ task: ScheduledTask, on host: Computer) {
        let draft = taskDraft
        if draft.editing == task.id, draft.computer == host.id, draft.changed {
            draft.back = true
        } else {
            draft.begin(on: host.id, form: TaskForm(task, today: taskBook(host).today), editing: task)
        }
        draft.open = true
    }

    /// "Repeat This…" of a message the person said in a chat: the form with
    /// its words, its profile, and the conversation its Terminal holds,
    /// once the computer tells which that is; over Scheduled Tasks.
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
        // Over the Tasks tab, the list in front again.
        panel = nil
        homeTab = .tasks
        compactColumn = .sidebar
        if visibility == .detailOnly { visibility = .all }
        host.conversations.read(on: host)
    }

    /// The book of a computer's tasks, made where there is none yet.
    func taskBook(_ host: Computer) -> TaskBook {
        if let book = taskBooks[host.id] { return book }
        let book = TaskBook()
        taskBooks[host.id] = book
        return book
    }

    private func fleetHas(_ id: UUID?) -> Bool { computers.contains { $0.id == id && $0.online } }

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

/// The form of a scheduled task: New Task and Edit, as the window's says
/// it, in rows that open a choice and the system's pickers of a date and a
/// time. Its times are the computer's clock's.
struct TaskFormSheet: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var picking = false
    @State private var preview = Told.idle
    /// What the chosen conversation has now, for the line under it.
    @State private var talkNow: TaskConversationNow?
    @State private var askedTalk = false
    @State private var formWidth: CGFloat = 0

    enum Told: Equatable {
        case idle
        case reading
        case ready(TaskSchedule)
        case refused(String)
    }

    private var draft: TaskDraft { fleet.taskDraft }
    private var hosts: [Computer] { fleet.computers.filter { $0.online && $0.profile.mode == .moonship } }
    private var host: Computer? { hosts.first { $0.id == draft.computer } }
    private var book: TaskBook? { host.flatMap { fleet.taskBooks[$0.id] } }
    private var zone: Int { book?.zone ?? TimeZone.current.secondsFromGMT() }
    private var profile: AgentProfile? { host?.agentProfiles?.first { $0.id == draft.form.profile } }
    /// The project chosen, as the computer lists it.
    private var project: ProjectWorkspace? {
        host?.projects.groups.compactMap(\.primary).first { $0.root == draft.form.project }
    }
    /// Its folder is no Git repository: each run works in it.
    private var plain: Bool {
        if let project { return !project.isGit }
        guard let id = draft.editing, let task = book?.task(id) else { return false }
        return task.notInGit && task.place == .workspace(folder: draft.form.project, branch: task.branchOfPlace)
    }

    var body: some View {
        NavigationStack {
            ScrollViewReader { scroll in
                Group {
                    if formWidth >= 620 {
                        // Two columns where it is wide (0.31, the inner screen):
                        // what and where at the left, when and its limits at the right.
                        HStack(alignment: .top, spacing: 0) {
                            Form {
                                top
                                name
                                words
                                computer
                                place
                                if !draft.form.inConversation { agent }
                            }
                            Form {
                                when
                                if !draft.form.inConversation { may }
                                check
                                limits
                                overlap
                                catchUp
                            }
                        }
                    } else {
                        Form {
                            top
                            name
                            words
                            computer
                            place
                            if !draft.form.inConversation { agent }
                            when
                            if !draft.form.inConversation { may }
                            check
                            limits
                            overlap
                            catchUp
                        }
                    }
                }
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { formWidth = $0 }
                .onChange(of: draft.refused) { _, refused in
                    if refused != nil { withAnimation { scroll.scrollTo("refused", anchor: .top) } }
                }
            }
            .navigationTitle(draft.editing == nil ? Text("New Task") : Text("Edit Task"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { draft.end() }.disabled(draft.sending).accessibilityIdentifier("task-form-cancel")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button {
                        save()
                    } label: {
                        if draft.sending {
                            draft.editing == nil ? Text("Making…") : Text("Saving…")
                        } else {
                            draft.editing == nil ? Text("Make Task") : Text("Save")
                        }
                    }
                    .fontWeight(.semibold)
                    .disabled(!ready)
                    .accessibilityIdentifier("task-form-save")
                }
            }
        }
        .fittedSheet()
        .sheetGround(theme.raisedSheet)
        // An edit with changes is left by Cancel or Save alone.
        .interactiveDismissDisabled(draft.sending || draft.editing != nil && draft.changed)
        .sheet(isPresented: $picking) {
            if let host {
                StartPicker(
                    computer: host,
                    agent: Binding(get: { draft.form.profile }, set: { draft.form.profile = $0 }),
                    model: Binding(get: { chosenModel }, set: { choose($0) }),
                    chatsOnly: true)
            }
        }
        .task(id: PreviewAsk(computer: draft.computer, line: draft.form.line)) { await ask() }
        .task(id: draft.form.inConversation ? draft.form.talk : nil) { await readTalk() }
        .task(id: draft.computer) {
            guard let host else { return }
            if fleet.taskBooks[host.id] == nil || book?.now == 0 { await fleet.taskBook(host).read(host) }
            if host.conversations.rows == nil || draft.held != nil { host.conversations.read(on: host) }
        }
        .onChange(of: host?.conversations.reading) { _, _ in hold() }
        .onAppear { hold() }
        .accessibilityIdentifier("task-form")
    }

    // MARK: Sections

    @ViewBuilder private var top: some View {
        let older = book?.older == true
        if draft.refused != nil || draft.back || older {
            Section {
                if older {
                    Text("Update Moonship there to schedule tasks on it.").foregroundStyle(Ink.waitingText)
                }
                if let refused = draft.refused {
                    Text(verbatim: refused).foregroundStyle(Ink.failed).id("refused")
                        .accessibilityIdentifier("task-form-refused")
                }
                if draft.back {
                    Text("What you wrote before is back, as you left it. Cancel lets it go.").foregroundStyle(Ink.secondary)
                }
            }
            .font(.subheadline)
        }
    }

    private var name: some View {
        Section {
            TextField("Nightly review", text: Binding(get: { draft.form.name }, set: { draft.form.name = $0 }))
                .accessibilityIdentifier("task-form-name")
        } header: {
            Text("Name")
        } footer: {
            Text("How the list and its notifications call it.")
        }
    }

    private var words: some View {
        Section {
            TextField(
                "What to Say", text: Binding(get: { draft.form.words }, set: { draft.form.words = $0 }), axis: .vertical
            )
            .lineLimit(3...)
            .accessibilityIdentifier("task-form-words")
        } header: {
            Text("What to Say")
        } footer: {
            VStack(alignment: .leading, spacing: 6) {
                Text(
                    "Sent to the agent each run, as a message in its chat; in a conversation, as one of yours that waits its turn."
                )
                // A phone names no file of the computer: those it has stay.
                if draft.editing != nil, draft.files > 0 {
                    Text(
                        verbatim: draft.files == 1
                            ? String(
                                localized:
                                    "This task has 1 file. Files can be changed on the computer only."
                            )
                            : String(
                                localized:
                                    "This task has \(draft.files) files. Files can be changed on the computer only."
                            ))
                }
            }
        }
    }

    @ViewBuilder private var computer: some View {
        if hosts.count > 1, draft.editing == nil {
            Section {
                Picker(
                    "Computer",
                    selection: Binding(
                        get: { draft.computer ?? hosts.first.map(\.id) ?? UUID() },
                        set: { id in
                            guard id != draft.computer, let other = hosts.first(where: { $0.id == id }) else { return }
                            // Its projects, profiles and conversations are its own.
                            draft.computer = id
                            draft.form.project = other.projects.groups.first?.primary?.root ?? ""
                            draft.form.branch = ""
                            draft.form.talk = nil
                            draft.form.model = ""
                            draft.form.effort = ""
                            if !(other.agentProfiles ?? []).contains(where: { $0.id == draft.form.profile }) {
                                draft.form.profile =
                                    other.agentProfiles?.first { !$0.hidden && other.canChat($0.agent) }?.id ?? "claude"
                            }
                        })
                ) {
                    ForEach(hosts) { other in Text(verbatim: fleet.computerName(other)).tag(other.id) }
                }
                .accessibilityIdentifier("task-form-computer")
            } header: {
                Text("Computer")
            } footer: {
                Text("Its Core runs the task, with every window closed; times are its clock's.")
            }
        }
    }

    private var place: some View {
        Section {
            Picker(
                "Where",
                selection: Binding(get: { draft.form.inConversation }, set: { draft.form.inConversation = $0 })
            ) {
                (plain ? Text("In the Folder Itself, Each Run") : Text("A New Workspace Each Run")).tag(false)
                Text("One Conversation, a New Message Each Run").tag(true)
            }
            .pickerStyle(.inline)
            .labelsHidden()
            .accessibilityIdentifier("task-form-where")
            if draft.form.inConversation {
                conversation
            } else {
                projectRow
                if plain {
                    Text("This folder is not in Git: each run works on your only copy.")
                        .font(.subheadline).foregroundStyle(Ink.waitingText)
                } else {
                    TextField(
                        "Branch, else the usual one",
                        text: Binding(get: { draft.form.branch }, set: { draft.form.branch = $0 })
                    )
                    .literalInput()
                    .accessibilityIdentifier("task-form-branch")
                }
            }
        } header: {
            Text("Where")
        } footer: {
            Text("A fresh workspace for each run, or one conversation that each run adds a message to.")
        }
    }

    @ViewBuilder private var projectRow: some View {
        let groups = host?.projects.groups.filter { $0.primary != nil } ?? []
        if groups.isEmpty {
            LabeledContent("Project") {
                Text(verbatim: draft.form.project.isEmpty ? String(localized: "Open a folder there first") : folderName)
            }
        } else {
            Picker("Project", selection: Binding(get: { draft.form.project }, set: { draft.form.project = $0 })) {
                if draft.form.project.isEmpty {
                    Text("Choose a Project").tag("")
                } else if !groups.contains(where: { $0.primary?.root == draft.form.project }) {
                    Text(verbatim: folderName).tag(draft.form.project)
                }
                ForEach(groups) { group in
                    if let root = group.primary?.root, let host {
                        Text(verbatim: host.projects.projectName(group)).tag(root)
                    }
                }
            }
            .pickerStyle(.navigationLink)
            .accessibilityIdentifier("task-form-project")
        }
    }

    private var folderName: String { (draft.form.project as NSString).lastPathComponent }

    @ViewBuilder private var conversation: some View {
        let rows = (host?.conversations.rows ?? []).filter(\.chat).prefix(40)
        let talks = rows.map { TaskForm.Talk(agent: $0.agent, id: $0.id, title: $0.title) }
        if talks.isEmpty, draft.form.talk == nil {
            LabeledContent("Conversation") {
                if host?.conversations.rows == nil {
                    Text("Reading…").foregroundStyle(Ink.tertiary)
                } else {
                    Text("No conversation there goes on as a chat")
                }
            }
        } else {
            Picker("Conversation", selection: Binding(get: { draft.form.talk }, set: { draft.form.talk = $0 })) {
                if let talk = draft.form.talk, !talks.contains(where: { $0.agent == talk.agent && $0.id == talk.id }) {
                    Text(verbatim: Self.title(talk)).tag(Optional(talk))
                }
                if draft.form.talk == nil { Text("Choose a Conversation").tag(TaskForm.Talk?.none) }
                ForEach(talks, id: \.self) { talk in Text(verbatim: Self.title(talk)).tag(Optional(talk)) }
            }
            .pickerStyle(.navigationLink)
            .accessibilityIdentifier("task-form-conversation")
        }
        if draft.form.talk != nil {
            let runs = TaskWords.runsWith(talkNow, asked: askedTalk)
            Text(verbatim: runs.words).font(.subheadline).foregroundStyle(runs.ink)
        }
    }

    /// "Review · Codex", as the window's menu names a conversation.
    private static func title(_ talk: TaskForm.Talk) -> String {
        let title = talk.title.isEmpty ? String(localized: "Untitled") : talk.title
        return title + " · " + AgentName.title(talk.agent)
    }

    private var agent: some View {
        Section {
            Button {
                picking = true
            } label: {
                HStack {
                    Text("Agent").foregroundStyle(.primary)
                    Spacer(minLength: 12)
                    StartChipLabel(
                        words: StartChip.words(
                            profile: profile, agent: draft.form.profile, chosen: chosenModel ?? own,
                            models: host?.modelLists[profile?.agent ?? ""]),
                        agent: profile?.agent ?? draft.form.profile,
                        left: profile.flatMap { profile in host.map { $0.planLeft(profile) } } ?? .nothing)
                    Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(Ink.tertiary)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .disabled(host?.agentProfiles == nil)
            .accessibilityIdentifier("task-form-agent")
        } header: {
            Text("Agent")
        } footer: {
            Text("The profile that starts as a chat, with its model and effort.")
        }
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

    private var when: some View {
        Section {
            Picker("How Often", selection: Binding(get: { draft.form.kind }, set: { kind($0) })) {
                ForEach(TaskForm.Kind.allCases, id: \.self) { kind in Text(Self.kindTitle(kind)).tag(kind) }
            }
            .accessibilityIdentifier("task-form-kind")
            switch draft.form.kind {
            case .once:
                DatePicker("Date", selection: dateBinding, displayedComponents: .date)
                time
            case .every:
                HStack(spacing: 10) {
                    Text("Every")
                    Spacer(minLength: 8)
                    TextField("Every", text: everyBinding, prompt: Text(verbatim: "1")).keyboardType(.numberPad)
                        .multilineTextAlignment(.trailing).frame(maxWidth: 80)
                    Picker("Every", selection: Binding(get: { draft.form.unit }, set: { draft.form.unit = $0 })) {
                        Text("Minutes").tag(TaskForm.Unit.minutes)
                        Text("Hours").tag(TaskForm.Unit.hours)
                    }
                    .pickerStyle(.segmented).fixedSize().labelsHidden()
                }
                .accessibilityIdentifier("task-form-every")
            case .daily, .weekdays:
                time
            case .weekly:
                days
                time
            case .monthly:
                Picker("Day of the Month", selection: Binding(get: { draft.form.day }, set: { draft.form.day = $0 })) {
                    ForEach(1...31, id: \.self) { day in Text(verbatim: String(day)).tag(day) }
                }
                time
            case .cron:
                TextField(
                    "Cron Line", text: Binding(get: { draft.form.cron }, set: { draft.form.cron = $0 }),
                    prompt: Text(verbatim: "0 9 * * 1-5")
                )
                .font(.body.monospaced()).literalInput()
                .accessibilityIdentifier("task-form-cron")
            }
            said
        } header: {
            Text("When")
        } footer: {
            Text(
                "On the computer's clock. Times the clock skips in spring come as much later; a time it shows twice in autumn runs once."
            )
        }
    }

    private func kind(_ kind: TaskForm.Kind) {
        // A once of a new task begins on the computer's day today.
        if kind == .once, draft.form.kind != .once, draft.editing == nil, let book { draft.form.date = book.today }
        draft.form.kind = kind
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

    /// The days of the week to choose, Monday first, as the window's.
    private var days: some View {
        var words = Calendar(identifier: .gregorian)
        words.locale = Locale(identifier: Bundle.main.preferredLocalizations.first ?? "en")
        let short = words.shortStandaloneWeekdaySymbols
        let whole = words.standaloneWeekdaySymbols
        return ChipFlow(spacing: 6) {
            ForEach([1, 2, 3, 4, 5, 6, 0], id: \.self) { day in
                let on = draft.form.days & (1 << day) != 0
                Button {
                    draft.form.days ^= 1 << day
                } label: {
                    Text(verbatim: day < short.count ? short[day] : String(day))
                        .font(.subheadline.weight(on ? .semibold : .regular))
                        .frame(minWidth: 40, minHeight: 34)
                        .padding(.horizontal, 4)
                        .foregroundStyle(on ? Ink.buttonLabel : Color.primary)
                        .background(on ? Ink.button : Ink.chip, in: .capsule)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(verbatim: day < whole.count ? whole[day] : String(day)))
                .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Days"))
    }

    /// The schedule as the computer reads it, and its next three runs; what
    /// it says where the schedule is wrong, in its words.
    @ViewBuilder private var said: some View {
        switch preview {
        case .idle:
            EmptyView()
        case .reading:
            Text("Reading…").font(.subheadline).foregroundStyle(Ink.tertiary)
        case .refused(let why):
            Text(verbatim: TaskWords.refusal(why)).font(.subheadline).foregroundStyle(Ink.failed)
                .accessibilityIdentifier("task-form-when-refused")
        case .ready(let schedule):
            let now = book?.clock ?? Date.now.timeIntervalSince1970
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: TaskWords.when(schedule.words, shape: shape, now: now, zone: zone))
                    .font(.subheadline.weight(.medium))
                ForEach(Array(schedule.next.enumerated()), id: \.offset) { item in
                    let words = TaskTime.run(item.element, now: now, zone: zone)
                    Text(verbatim: item.offset == 0 ? String(localized: "Next: \(words)") : String(localized: "Then: \(words)"))
                        .font(.subheadline).foregroundStyle(Ink.secondary)
                }
                if schedule.next.isEmpty {
                    Text("It does not run again.").font(.subheadline).foregroundStyle(Ink.waitingText)
                }
            }
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("task-form-next")
        }
    }

    /// The form's schedule in the parts its words are said from.
    private var shape: ScheduledTask.Shape {
        let day = draft.form.date.split(separator: "-").compactMap { Int($0) }
        return ScheduledTask.Shape(
            kind: draft.form.kind.rawValue,
            date: day.count == 3 ? DateComponents(year: day[0], month: day[1], day: day[2]) : nil,
            at: draft.form.at, days: draft.form.kind == .weekly ? draft.form.days : 0)
    }

    private var may: some View {
        Section {
            ForEach(TaskForm.mays, id: \.self) { may in
                let mode = TaskWords.mode(may)
                choice(mode.title, mode.about, chosen: draft.form.may == may, ink: may == "full" ? Ink.waitingText : Ink.secondary) {
                    draft.form.may = may
                }
                .accessibilityIdentifier("task-form-may-" + may)
            }
            // Why its runs cannot start so, as the computer said it of the
            // task as it is.
            if let id = draft.editing, let task = book?.task(id), !task.barred.isEmpty,
                draft.form.may == draft.start.may, draft.form.profile == draft.start.profile
            {
                Text(verbatim: ChatWords.sentences(task.barred)).font(.subheadline).foregroundStyle(Ink.waitingText)
            }
            Text(
                "The agent's own settings and the repository's settings for it still apply: what they allow, it does without asking."
            )
            .font(.footnote).foregroundStyle(Ink.secondary)
        } header: {
            Text("What the Agent May Do Unattended")
        } footer: {
            Text(
                "Its agent starts in it before it reads a word. Where its agent offers less, it runs with less, never more."
            )
        }
    }

    private var check: some View {
        Section {
            TextField("None: every run goes", text: Binding(get: { draft.form.check }, set: { draft.form.check = $0 }))
                .font(.body.monospaced()).literalInput()
                .accessibilityIdentifier("task-form-check")
        } header: {
            Text("Check First")
        } footer: {
            Text(
                "A command run in the project's folder before each scheduled run, for at most a minute. The run goes only where it ends with 0; Run Now skips it."
            )
        }
    }

    private var limits: some View {
        Section {
            Picker("Time Limit", selection: Binding(get: { draft.form.limit }, set: { draft.form.limit = $0 })) {
                let offered = TaskForm.limits.contains(draft.form.limit) ? TaskForm.limits : (TaskForm.limits + [draft.form.limit]).sorted()
                ForEach(offered, id: \.self) { minutes in Text(verbatim: Self.limit(minutes)).tag(minutes) }
            }
            .accessibilityIdentifier("task-form-limit")
        } header: {
            Text("Time Limit")
        } footer: {
            Text("Its turn is stopped once it worked this long; time it waits for your answer does not count.")
        }
    }

    /// "No Limit", "30 Minutes", "1 Hour", "8 Hours".
    static func limit(_ minutes: Int) -> String {
        if minutes == 0 { return String(localized: "No Limit") }
        if minutes == 60 { return String(localized: "1 Hour") }
        if minutes % 60 == 0 { return String(localized: "\(minutes / 60) Hours") }
        return String(localized: "\(minutes) Minutes")
    }

    private var overlap: some View {
        Section {
            ForEach(TaskForm.overlaps, id: \.self) { way in
                let words = Self.overlapWords(way)
                choice(words.title, words.about, chosen: draft.form.overlap == way, ink: Ink.secondary) {
                    draft.form.overlap = way
                }
                .accessibilityIdentifier("task-form-overlap-" + way)
            }
        } header: {
            Text("If the Last Run Still Goes")
        }
    }

    static func overlapWords(_ way: String) -> (title: String, about: String) {
        switch way {
        case "queue":
            (String(localized: "Run It After"), String(localized: "One run waits and starts when the last one ends; never more than one."))
        case "stop":
            (String(localized: "Stop the Last Run"), String(localized: "The last run's turn is stopped, and the new one starts."))
        default:
            (String(localized: "Skip This Run"), String(localized: "The new run is left out, and its history says so."))
        }
    }

    private var catchUp: some View {
        Section {
            Toggle(
                "Catch Up After Sleep", isOn: Binding(get: { draft.form.catchUp }, set: { draft.form.catchUp = $0 })
            )
            .toggleStyle(GreenSwitch())
            .accessibilityIdentifier("task-form-catch-up")
        } footer: {
            Text("A time missed while this computer slept or was off runs once when it wakes.")
        }
    }

    /// A choice that says what it does before it is chosen: its title, its
    /// line, and a check where it is the one chosen.
    private func choice(_ title: String, _ about: String, chosen: Bool, ink: Color, pick: @escaping () -> Void)
        -> some View
    {
        Button(action: pick) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: title).foregroundStyle(.primary)
                    Text(verbatim: about).font(.footnote).foregroundStyle(ink).fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 8)
                Image(systemName: "checkmark").font(.body.weight(.semibold)).foregroundStyle(Ink.working)
                    .opacity(chosen ? 1 : 0).accessibilityHidden(true)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
    }

    // MARK: Values

    /// The form's times on a day of no clock change: a time of day is what
    /// the computer's clock reads, whatever this phone's zone is.
    private var timeBinding: Binding<Date> {
        Binding(
            get: {
                let parts = draft.form.at.split(separator: ":").compactMap { Int($0) }
                let calendar = Calendar.current
                return calendar.date(
                    from: DateComponents(
                        year: 2026, month: 1, day: 1, hour: parts.first ?? 9, minute: parts.count > 1 ? parts[1] : 0))
                    ?? .now
            },
            set: { date in
                let parts = Calendar.current.dateComponents([.hour, .minute], from: date)
                draft.form.at = String(format: "%02d:%02d", parts.hour ?? 9, parts.minute ?? 0)
            })
    }

    private var dateBinding: Binding<Date> {
        Binding(
            get: {
                let parts = draft.form.date.split(separator: "-").compactMap { Int($0) }
                guard parts.count == 3 else { return .now }
                return Calendar.current.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2], hour: 12))
                    ?? .now
            },
            set: { date in
                let parts = Calendar.current.dateComponents([.year, .month, .day], from: date)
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

    /// The form can be sent: a computer that takes it, a place, and words
    /// that fit.
    private var ready: Bool {
        guard let host, host.canInteract, book?.older != true, !draft.sending else { return false }
        if draft.form.inConversation ? draft.form.talk == nil : draft.form.project.isEmpty { return false }
        return draft.editing == nil || draft.changed
    }

    // MARK: Asking

    private struct PreviewAsk: Equatable {
        let computer: UUID?
        let line: String
    }

    /// The schedule as the computer reads it, asked once the person stops
    /// changing it for a moment.
    private func ask() async {
        guard let host, host.canInteract else {
            preview = .idle
            return
        }
        try? await Task.sleep(for: .milliseconds(350))
        guard !Task.isCancelled else { return }
        if case .ready = preview {} else { preview = .reading }
        let answer = await host.projectAnswer(["tasks", "when", draft.form.line])
        guard !Task.isCancelled else { return }
        switch answer {
        case .success(let value):
            preview = TaskSchedule(value).map(Told.ready) ?? .refused(String(localized: "Its answer could not be read."))
        case .failure(let why): preview = .refused(why.words)
        }
    }

    /// What the conversation chosen has now.
    private func readTalk() async {
        talkNow = nil
        askedTalk = false
        guard let host, let talk = draft.form.talk, draft.form.inConversation else { return }
        if case .success(let answer) = await host.projectAnswer(["tasks", "conversation", talk.agent, talk.id]) {
            guard !Task.isCancelled else { return }
            talkNow = TaskConversationNow(answer)
        }
        askedTalk = true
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

    private func save() {
        guard let host, ready else { return }
        guard draft.form.wordsFit else {
            draft.refused = ChatWords.sentences("The words are at most 16 KB.")
            return
        }
        let id = draft.editing
        let args = id.map { draft.form.edit($0, seen: draft.seen, from: draft.start) } ?? draft.form.add
        draft.sending = true
        draft.refused = nil
        let book = fleet.taskBook(host)
        Task {
            let answer = await host.projectAnswer(args)
            draft.sending = false
            switch answer {
            case .success:
                draft.end()
                await book.read(host)
            case .failure(let why):
                // Changed elsewhere: the task as it is now, with what was
                // written here kept.
                if why.words == "Changed elsewhere: the form shows the task as it is now.", let id {
                    await book.read(host)
                    if let task = book.task(id) {
                        let fresh = TaskForm(task, today: book.today)
                        draft.form = draft.form.rebased(from: draft.start, onto: fresh)
                        draft.start = fresh
                        draft.seen = task.edited
                        draft.files = task.files
                    }
                }
                draft.refused = TaskWords.refusal(why.words)
            }
        }
    }
}

extension ScheduledTask {
    /// The branch its place names; none for a conversation's.
    var branchOfPlace: String {
        if case .workspace(_, let branch) = place { return branch }
        return ""
    }
}

extension TaskTime {
    /// A run as the computer says it, "Tomorrow at 09:00 (in 14 hours)", in
    /// the phone's language; as it came where its form is not known.
    static func run(_ words: String, now: Double, zone: Int) -> String {
        guard let found = TaskSchedule.moment(words, now: now, zone: zone) else { return words }
        let day = Self.moment(found.at, now: now, zone: zone)
        guard let unit = found.unit else { return String(localized: "\(day) (\(String(localized: "in a moment")))") }
        var parts = DateComponents()
        parts.setValue(found.away, for: unit)
        let away = RelativeDateTimeFormatter()
        away.unitsStyle = .full
        return String(localized: "\(day) (\(away.localizedString(from: parts)))")
    }
}
