import MoonshipBridge
import SwiftUI

/// One changed file, once, however Git splits it between index and tree.
struct ChangedFile: Identifiable {
    let path: String
    let entry: Change
    var id: String { path }
    var code: Character {
        if entry.untracked { return "A" }
        let pair = Array(entry.status)
        let staged = pair.first ?? " "
        let tree = pair.last ?? " "
        return tree != " " ? tree : staged
    }
}

/// What a workspace changed and what comes next for it, in the order of the
/// desktop's panel: branch, pull request, the next step, files, commits.
struct ChangesView: View {
    let host: Computer
    let terminal: Terminal
    var inPanel = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.openURL) private var openURL
    @Environment(\.theme) private var theme
    @State private var repo: Repository?
    @State private var failure: String?
    @State private var revision = UUID()
    @State private var counts = [String: (Int, Int)]()
    @State private var commits: [ReviewRevision] = []
    @State private var branchTotal: (Int, Int)?
    @State private var result: String?
    @State private var busy = false
    @State private var committing: CommitPreview?
    @State private var proposing: PullRequestPreview?
    @State private var pushing: PushPreview?
    @State private var issue: String?
    /// A step of 0.29 that asks first, and the stash a discard kept, for Undo.
    @State private var asking: OnwardQuestion?
    /// The branch's commits read past the first page with Show more (0.31).
    @State private var older: [ShipStatus.Commits.Commit] = []
    @State private var olderMore = true
    @State private var amending: AmendDraft?
    @State private var switching: BranchChoice?
    /// A step has been at work for some seconds (0.31): Git may merge,
    /// rebase or run hooks there for minutes.
    @State private var slowStep = false
    @State private var discarded: String?

    private var item: ProjectWorkspace? { host.projects.row(for: terminal.id)?.workspace }
    private var ship: ShipStatus? { item.flatMap { host.projects.ships[$0.id.key] } }
    private var folder: String { terminal.facts.folder.isEmpty ? terminal.workspaceFolder : terminal.facts.folder }

    private var files: [ChangedFile] {
        var seen = Set<String>()
        return (repo?.changes ?? []).compactMap { change in
            seen.insert(change.path).inserted ? ChangedFile(path: change.path, entry: change) : nil
        }
    }

    /// The files as the computer counts them, where it does; else from Git's
    /// list, each counted from its patch.
    private var rows: [(path: String, code: Character, lines: (Int, Int)?, entry: Change?)] {
        if let changes = ship?.changes {
            let entries = Dictionary(files.map { ($0.path, $0.entry) }, uniquingKeysWith: { a, _ in a })
            return changes.map { file in
                let lines = file.added.map { ($0, file.removed ?? 0) }
                return (file.path, file.status.first ?? "M", lines, entries[file.path])
            }
        }
        return files.map { ($0.path, $0.code, counts[$0.path], $0.entry) }
    }

    /// The branch's own commits since the base: the computer's, where it
    /// sends them; else read from the history here.
    private var shown: [ReviewRevision] {
        if let own = ship?.commits {
            return own.list.compactMap { commit in
                commit.revision.map {
                    ReviewRevision(
                        id: $0.id, name: commit.subject, detail: "@\(commit.time)", short: "", isBranch: false)
                }
            }
        }
        return commits
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    branchLine
                    pullRequestLine
                    nextStep
                    if let paused = ship?.paused {
                        PausedSection(
                            paused: paused, branch: ship?.branch ?? "", busy: busy,
                            settle: { path, how in settle(path, how) }, hand: { hand(paused) },
                            take: { onward($0) })
                    }
                    fileSection
                    commitSection
                    if busy && slowStep {
                        HStack(spacing: 8) {
                            ProgressView().controlSize(.small)
                            Text("Still working on the computer…")
                        }
                        .font(.footnote).foregroundStyle(Ink.secondary).padding(.horizontal, 10).padding(.top, 8)
                        .accessibilityIdentifier("changes-still-working")
                    }
                    if let failure {
                        Text(verbatim: failure).font(.footnote).foregroundStyle(Ink.failed).padding(.horizontal, 10)
                            .padding(.top, 12)
                    }
                    if repo != nil && files.isEmpty && commits.isEmpty && ship?.pr == nil {
                        Text("No changes").foregroundStyle(Ink.tertiary).frame(maxWidth: .infinity)
                            .padding(.top, 80)
                    }
                }
                .padding(.horizontal, 8).padding(.bottom, 20)
            }
            .refreshable { refresh(github: true) }
            // In OLED the sheet's own ground, the one every sheet has.
            .background(inPanel || theme.background == 0 ? Color.clear : Ink.card)
            .navigationTitle(inPanel ? "" : String(localized: "Changes")).navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if !inPanel {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Close", systemImage: "xmark") { fleet.panel = nil }.keyboardShortcut(.cancelAction)
                    }
                    ToolbarItem(placement: .primaryAction) {
                        ReviewNotesLink(host: host, terminal: terminal, folder: folder)
                    }
                }
            }
        }
        .tint(.primary)
        .task(id: revision) { await load() }
        .task(id: busy) {
            slowStep = false
            guard busy else { return }
            try? await Task.sleep(for: .seconds(4))
            if !Task.isCancelled && busy { slowStep = true }
        }
        .onAppear { refresh(github: true) }
        .sheet(item: $committing) { preview in
            NavigationStack {
                CommitSheet(preview: preview) { message, paths in commit(preview, message: message, paths: paths) }
            }
            .sheetGround(theme.background == 0 ? theme.raisedSheet : Ink.card)
        }
        .sheet(item: $amending) { draft in
            NavigationStack {
                AmendSheet(draft: draft) { message in
                    amending = nil
                    guard let item else { return }
                    busy = true
                    Task {
                        defer { busy = false }
                        await finish(["amend", item.id.word, draft.id, message])
                    }
                }
            }
            .sheetGround(theme.background == 0 ? theme.raisedSheet : Ink.card)
        }
        .sheet(item: $switching) { choice in
            NavigationStack {
                BranchSheet(choice: choice) { branch, new in
                    switching = nil
                    guard let item else { return }
                    busy = true
                    Task {
                        defer { busy = false }
                        await finish(["switch", item.id.word, choice.id, branch] + (new ? ["new"] : []))
                    }
                }
            }
            .sheetGround(theme.background == 0 ? theme.raisedSheet : Ink.card)
        }
        .sheet(item: $proposing) { preview in
            NavigationStack {
                PullRequestSheet(preview: preview, repo: ship?.repo ?? preview.repo) { title, body, draft in
                    open(preview, title: title, body: body, draft: draft)
                }
            }
            .sheetGround(theme.background == 0 ? theme.raisedSheet : Ink.card)
        }
        .confirmationDialog(
            pushing.map { String(localized: "Push \($0.branch) to \($0.remote)?") } ?? "",
            isPresented: Binding(get: { pushing != nil }, set: { if !$0 { pushing = nil } }), titleVisibility: .visible,
            presenting: pushing
        ) { preview in
            Button("Push") { push(preview) }
            Button("Cancel", role: .cancel) {}
        } message: { preview in
            Text(
                "Hooks run on \(fleet.computerName(host)) before it goes to \(preview.destination). \(preview.signed ? String(localized: "The commits are signed there.") : "")"
            )
        }
        .alert(
            Text(verbatim: asking?.title ?? ""), isPresented: Binding(get: { asking != nil }, set: { if !$0 { asking = nil } }),
            presenting: asking
        ) { question in
            Button(question.button, role: question.step == .continue ? nil : .destructive) { answer(question) }
            Button("Cancel", role: .cancel) {}
        } message: { question in
            Text(verbatim: question.message)
        }
        .alert("Changes", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: ChatWords.sentences(issue ?? ""))
        }
    }

    // MARK: Lines

    private var branchLine: some View {
        HStack(spacing: 8) {
            Image(systemName: "arrow.triangle.branch").font(.system(size: 13)).foregroundStyle(Ink.secondary)
            Text(verbatim: ReviewSource.visible(ship?.branch ?? repo?.branch ?? item?.branch ?? ""))
                .fontWeight(.medium).lineLimit(1).truncationMode(.middle)
            if let ship, !ship.base.isEmpty, ship.base != ship.branch {
                Text("from \(Self.plain(ship.base))").foregroundStyle(Ink.tertiary).lineLimit(1).fixedSize()
            }
            Spacer(minLength: 0)
            if item != nil {
                Button("Switch Branch…") { switchBranch() }.font(.subheadline.weight(.medium))
                    .foregroundStyle(.primary).disabled(busy || !host.canInteract)
            }
        }
        .font(.subheadline).padding(.horizontal, 10).padding(.top, 10).padding(.bottom, 10)
    }

    @ViewBuilder private var pullRequestLine: some View {
        if let pr = ship?.pr {
            Button {
                // A computer that reads pull requests shows its page here.
                if host.readsPulls {
                    fleet.panel = .pull(host.id, terminal.id)
                } else if let url = URL(string: pr.url) {
                    openURL(url)
                }
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "arrow.triangle.pull").font(.system(size: 13))
                        .foregroundStyle(
                            pr.state == .merged ? Color.purple : pr.state == .closed ? Ink.failed : Ink.done)
                    Text(verbatim: "#\(pr.number)")
                    Text(Self.word(pr.state)).foregroundStyle(Ink.secondary)
                    Spacer(minLength: 0)
                    if pr.checks != .none && pr.state != .merged {
                        Circle().fill(Self.ink(pr.checks)).frame(width: 6, height: 6)
                        Text(Self.word(pr.checks)).foregroundStyle(Ink.secondary)
                    }
                }
                .font(.subheadline).padding(.horizontal, 10).frame(minHeight: 30).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.bottom, 8)
            .accessibilityIdentifier("changes-pull-request")
        }
    }

    /// The one wide button that names what comes next, and a menu of the
    /// other steps that can be taken. When nothing comes next, a quiet line.
    @ViewBuilder private var nextStep: some View {
        let onwardLabel = ship.flatMap { Onward.label($0.step, $0) }
        if let ship, onwardLabel != nil || (ship.next != .none && ship.step != "none") {
            HStack(spacing: 0) {
                Button {
                    if onwardLabel != nil { onwardFirst(ship) } else { take(ship.next) }
                } label: {
                    Group {
                        if busy {
                            ProgressView().tint(Ink.buttonLabel)
                        } else {
                            Text(onwardLabel ?? label(ship.next, ship))
                        }
                    }
                    .font(.body.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 44)
                }
                .disabled(busy || !host.canInteract)
                .accessibilityIdentifier("next-step")
                let others = steps(ship).filter { onwardLabel != nil || $0 != ship.next }
                let more = onwardSteps(ship)
                if item != nil {
                    Rectangle().fill(Ink.buttonLabel.opacity(0.18)).frame(width: 1, height: 44)
                    Menu {
                        ForEach(others, id: \.self) { step in Button(label(step, ship)) { take(step) } }
                        ForEach(more, id: \.0) { step in
                            Button(step.0, role: step.1 == .discard ? .destructive : nil) { onward(step.1) }
                        }
                        Divider()
                        if ship.commits?.list.isEmpty == false || ship.ahead > 0 {
                            Button("Amend Last Commit…") { amend() }.accessibilityIdentifier("changes-amend")
                        }
                        Button("Switch Branch…") { switchBranch() }.accessibilityIdentifier("changes-switch")
                    } label: {
                        Image(systemName: "chevron.down").font(.system(size: 14, weight: .semibold))
                            .frame(width: 44, height: 44).contentShape(.rect)
                    }
                    .disabled(busy).accessibilityLabel("Other steps").accessibilityIdentifier("next-steps")
                }
            }
            .foregroundStyle(Ink.buttonLabel).background(Ink.button, in: .rect(cornerRadius: 12))
            .buttonStyle(.plain).padding(.horizontal, 4).padding(.bottom, 4)
            if let result {
                said(result)
            } else if !ship.why.isEmpty, onwardLabel != nil {
                quiet(ship.why)
            }
        } else if let line = result ?? ship.flatMap({ ($0.step.isEmpty ? $0.reason : $0.why).nilIfEmpty }) {
            if ship?.remoteless == true, ship?.paused == nil, result == nil {
                // As the window's dim step: what would come, and why not now.
                Button {} label: {
                    Text("Commit").font(.body.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 44)
                }
                .disabled(true).foregroundStyle(Ink.secondary).background(Ink.chip, in: .rect(cornerRadius: 12))
                .buttonStyle(.plain).padding(.horizontal, 4).padding(.bottom, 4)
                .accessibilityIdentifier("next-step-off")
            }
            said(line)
            if let ship, !onwardSteps(ship).isEmpty, result == nil {
                HStack(spacing: 14) {
                    ForEach(onwardSteps(ship), id: \.0) { step in
                        Button(step.0, role: step.1 == .discard ? .destructive : nil) { onward(step.1) }
                            .font(.footnote.weight(.semibold)).disabled(busy)
                    }
                }
                .padding(.horizontal, 10).padding(.top, 6)
            }
        }
    }

    /// The result of a step, with Undo after a discard.
    private func said(_ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            quiet(text)
            if let stash = discarded, result == text {
                Button("Undo") { restore(stash) }.font(.footnote.weight(.semibold)).disabled(busy)
                    .accessibilityIdentifier("changes-undo")
            }
        }
    }

    private func quiet(_ text: String) -> some View {
        // The computer's words: in the phone's language by the engine's table.
        Text(verbatim: ChatWords.sentences(text)).font(.footnote).foregroundStyle(Ink.secondary).padding(.horizontal, 10)
            .padding(.top, 6)
            .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
            .accessibilityIdentifier("changes-result")
    }

    /// Staged and Changes (0.31): each file once in each group it is in,
    /// with a box that moves it, and the group's own step.
    @ViewBuilder private var fileSection: some View {
        let rows = rows
        if !rows.isEmpty {
            let byPath = Dictionary((ship?.changes ?? []).map { ($0.path, $0) }, uniquingKeysWith: { a, _ in a })
            let staged = rows.filter { row in byPath[row.path]?.staged ?? row.entry?.staged ?? false }
            let changed = rows.filter { row in byPath[row.path]?.unstaged ?? row.entry.map { $0.modified || $0.untracked } ?? true }
            if !staged.isEmpty {
                group(String(localized: "Staged · \(staged.count)"), step: String(localized: "Unstage all")) {
                    stage(nil, on: false)
                }
                ForEach(staged, id: \.path) { file($0, staged: true) }
            }
            if !changed.isEmpty {
                group(String(localized: "Changes · \(changed.count)"), step: String(localized: "Stage all")) {
                    stage(nil, on: true)
                }
                ForEach(changed, id: \.path) { file($0, staged: false) }
            }
        }
    }

    private func group(_ title: String, step: String, act: @escaping () -> Void) -> some View {
        HStack {
            Text(verbatim: title)
            Spacer()
            Button(step, action: act).font(.footnote.weight(.semibold)).foregroundStyle(.primary)
                .disabled(busy || !host.canInteract)
        }
        .font(.footnote.weight(.semibold)).foregroundStyle(Ink.secondary)
        .padding(.horizontal, 10).padding(.top, 18).padding(.bottom, 4)
    }

    private func file(_ row: (path: String, code: Character, lines: (Int, Int)?, entry: Change?), staged: Bool) -> some View {
        HStack(spacing: 4) {
            Button {
                stage(row.path, on: !staged)
            } label: {
                Image(systemName: staged ? "checkmark.square.fill" : "square").font(.system(size: 17))
                    .foregroundStyle(staged ? Color.primary : Ink.secondary)
                    .frame(width: 36, height: 36).contentShape(.rect)
            }
            .buttonStyle(.plain).disabled(busy || !host.canInteract)
            .accessibilityLabel(staged ? Text("Unstage") : Text("Stage"))
            .accessibilityIdentifier((staged ? "changes-unstage-" : "changes-stage-") + row.path)
            NavigationLink {
                if let repo, let entry = row.entry {
                    PatchView(
                        host: host, terminal: terminal, repo: repo, file: entry,
                        staged: staged, folder: folder, version: nil,
                        refresh: { refresh() })
                }
            } label: {
                fileRow(name: row.path, code: row.code, count: row.lines)
            }
            .buttonStyle(.plain).disabled(row.entry == nil)
            .accessibilityIdentifier("changes-file-" + row.path)
        }
    }

    /// Stages or unstages a file, or every file where none is named: by the
    /// computer's own step (0.31), else by Git over this phone's connection.
    private func stage(_ path: String?, on: Bool) {
        guard let item, !busy else { return }
        busy = true
        result = nil
        Task {
            defer { busy = false }
            let words = path.map { [on ? "stage" : "unstage", item.id.word, "--", $0] }
                ?? [on ? "stage-all" : "unstage-all", item.id.word]
            switch await host.projectAnswer(words) {
            case .success(let answer):
                if let said = answer["message"]?.string, !said.isEmpty { result = said }
            case .failure(let refusal) where refusal.words == "Unknown Projects command.":
                // A computer of before 0.31: Git itself, file by file, where this phone reaches it.
                guard let session = host.ssh, let repo else {
                    issue = String(localized: "Update Moonship on that computer to do this here.")
                    return
                }
                let chosen = repo.changes.filter { path == nil || $0.path == path }
                    .filter { on ? ($0.modified || $0.untracked) : $0.staged }
                do {
                    for change in chosen { try await session.setStaged(on, file: change, in: repo) }
                } catch { issue = error.localizedDescription }
            case .failure(let refusal): issue = refusal.words
            }
            refresh()
        }
    }

    @ViewBuilder private var commitSection: some View {
        let commits = shown
        if !commits.isEmpty {
            let more = ship?.commits?.more == true
            header(
                more ? String(localized: "Commits on this branch · \(commits.count + older.count)+")
                    : String(localized: "Commits on this branch · \(commits.count + older.count)"),
                lines: ship?.commits.map { ($0.added, $0.removed) } ?? branchTotal)
            ForEach(commits + older.compactMap { commit in
                commit.revision.map {
                    ReviewRevision(id: $0.id, name: commit.subject, detail: "@\(commit.time)", short: "", isBranch: false)
                }
            }) { commit in
                NavigationLink {
                    CommitFiles(host: host, terminal: terminal, commit: commit, folder: folder)
                } label: {
                    HStack(spacing: 10) {
                        Image(systemName: "smallcircle.filled.circle").font(.system(size: 11))
                            .foregroundStyle(Ink.tertiary)
                        Text(verbatim: commit.name).lineLimit(1)
                        Spacer(minLength: 0)
                        Text(verbatim: Self.age(commit.detail)).font(.caption).foregroundStyle(Ink.tertiary)
                    }
                    .font(.subheadline).padding(.horizontal, 10).frame(minHeight: 36).contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
            if more && olderMore {
                Button("Show more") { showMore(after: commits.count + older.count) }
                    .font(.subheadline.weight(.medium)).padding(.horizontal, 10).frame(minHeight: 36)
                    .disabled(busy).accessibilityIdentifier("changes-commits-more")
            }
        }
    }

    /// The next 30 of the branch's commits (0.31's `log`); a computer of
    /// before says so once.
    private func showMore(after skip: Int) {
        guard let item, !busy else { return }
        busy = true
        Task {
            defer { busy = false }
            var words = ["log", item.id.word, String(skip), "30"]
            if let base = ship?.since { words.append(base) }
            switch await host.projectAnswer(words) {
            case .success(let answer):
                let read = (answer["commits"]?.array ?? []).prefix(200).compactMap(ShipStatus.Commits.Commit.init)
                older += read
                olderMore = answer["more"]?.bool ?? false
            case .failure(let refusal):
                olderMore = false
                issue = refusal.words == "Unknown Projects command."
                    ? String(localized: "Update Moonship on that computer to do this here.") : refusal.words
            }
        }
    }

    private func header(_ title: String, lines: (Int, Int)?) -> some View {
        HStack {
            Text(verbatim: title)
            Spacer()
            if let lines {
                HStack(spacing: 5) {
                    if lines.0 > 0 || lines.1 == 0 { Text(verbatim: "+\(lines.0)").foregroundStyle(Ink.added) }
                    if lines.1 > 0 { Text(verbatim: "−\(lines.1)").foregroundStyle(Ink.removed) }
                }
                .monospacedDigit()
            }
        }
        .font(.footnote.weight(.semibold)).foregroundStyle(Ink.secondary)
        .padding(.horizontal, 10).padding(.top, 18).padding(.bottom, 4)
    }

    private func fileRow(name: String, code: Character, count: (Int, Int)?) -> some View {
        HStack(spacing: 9) {
            Text(verbatim: (name as NSString).lastPathComponent).lineLimit(1).layoutPriority(1)
            let folder = (name as NSString).deletingLastPathComponent
            if !folder.isEmpty {
                Text(verbatim: folder).font(.caption).foregroundStyle(Ink.tertiary).lineLimit(1).truncationMode(.head)
            }
            Spacer(minLength: 4)
            // Changed, New, Deleted: Git's letters said in words (0.31).
            Self.change(code).font(.caption).foregroundStyle(code == "A" || code == "?" ? Ink.done : code == "D" ? Ink.failed : Ink.secondary)
            if let count {
                HStack(spacing: 4) {
                    if count.0 > 0 || count.1 == 0 { Text(verbatim: "+\(count.0)").foregroundStyle(Ink.added) }
                    if count.1 > 0 { Text(verbatim: "−\(count.1)").foregroundStyle(Ink.removed) }
                }
                .font(.caption).monospacedDigit()
            }
        }
        .font(.subheadline).padding(.horizontal, 10).frame(minHeight: 36).contentShape(.rect)
    }

    static func change(_ code: Character) -> Text {
        switch code {
        case "A", "?": Text("New")
        case "D": Text("Deleted")
        case "R": Text("Renamed")
        default: Text("Changed")
        }
    }

    // MARK: Steps

    private func steps(_ ship: ShipStatus) -> [ShipStatus.Next] {
        var steps = [ShipStatus.Next]()
        if ship.files > 0 { steps.append(.commit) }
        // Nowhere to push: no step pushes.
        if ship.ahead > 0 && !ship.remoteless { steps.append(.push) }
        if ship.pr == nil && ship.published && ship.ahead == 0 && !ship.repo.isEmpty { steps.append(.open) }
        if ship.pr != nil { steps.append(.view) }
        if item?.canDelete == true { steps.append(.delete) }
        if !steps.contains(ship.next) { steps.insert(ship.next, at: 0) }
        return steps
    }

    private func label(_ step: ShipStatus.Next, _ ship: ShipStatus) -> String {
        switch step {
        case .commit:
            ship.files == 1 ? String(localized: "Commit 1 file…") : String(localized: "Commit \(ship.files) files…")
        case .push:
            ship.ahead == 1 ? String(localized: "Push 1 commit") : String(localized: "Push \(ship.ahead) commits")
        case .open: String(localized: "Open pull request…")
        case .view: ship.pr.map { String(localized: "View #\($0.number)") } ?? String(localized: "View pull request")
        case .delete: String(localized: "Delete workspace…")
        case .none: ""
        }
    }

    private func take(_ step: ShipStatus.Next) {
        guard let item, let bridge = host.bridge, !busy else { return }
        switch step {
        case .view:
            if host.readsPulls {
                fleet.panel = .pull(host.id, terminal.id)
            } else if let url = (ship?.pr?.url).flatMap(URL.init(string:)) {
                openURL(url)
            }
        case .delete:
            fleet.panel = .delete(host.id, item)
        case .commit, .push, .open:
            busy = true
            result = nil
            Task {
                defer { busy = false }
                do {
                    switch step {
                    case .commit: committing = try await bridge.previewCommit(item.id)
                    case .open:
                        let preview = try await bridge.previewPullRequest(item.id)
                        if let pr = preview.pr {
                            result = String(localized: "#\(pr.number) is open already.")
                            refresh(github: true)
                        } else {
                            proposing = preview
                        }
                    default:
                        // Goes at once; asks first only when hooks run there.
                        let preview = try await bridge.previewPush(item.id)
                        if preview.hooks { pushing = preview } else { push(preview) }
                    }
                } catch { issue = error.localizedDescription }
            }
        case .none: break
        }
    }

    private func commit(_ preview: CommitPreview, message: String, paths: [String]?) {
        guard let item, let bridge = host.bridge else { return }
        committing = nil
        busy = true
        Task {
            defer { busy = false }
            do {
                result = try await bridge.commit(item.id, preview, message: message, paths: paths).message
            } catch { issue = error.localizedDescription }
            refresh()
        }
    }

    private func push(_ preview: PushPreview) {
        guard let item, let bridge = host.bridge else { return }
        pushing = nil
        busy = true
        Task {
            defer { busy = false }
            do { result = try await bridge.push(item.id, preview).message } catch { issue = error.localizedDescription }
            refresh(github: true)
        }
    }

    private func open(_ preview: PullRequestPreview, title: String, body: String, draft: Bool) {
        guard let item, let bridge = host.bridge else { return }
        proposing = nil
        busy = true
        Task {
            defer { busy = false }
            do {
                let made = try await bridge.openPullRequest(item.id, preview, title: title, body: body, draft: draft)
                result = String(localized: "Opened #\(made.pr.number).")
            } catch {
                // A lost reply: look before anything else.
                issue = error.localizedDescription
            }
            refresh(github: true)
        }
    }

    // MARK: Steps of 0.29

    /// The steps of 0.29 under the arrow: those that are not the button's.
    private func onwardSteps(_ ship: ShipStatus) -> [(String, OnwardStep)] {
        guard !ship.step.isEmpty, ship.paused == nil else { return [] }
        var steps = [(String, OnwardStep)]()
        if ship.behind > 0, ship.step != "pull", !ship.rewritten { steps.append((String(localized: "Pull"), .pull)) }
        if ship.baseNew > 0, ship.step != "update" {
            steps.append(
                (String(localized: "Update from \(Onward.plain(ship.baseFrom.isEmpty ? ship.base : ship.baseFrom))"), .update))
        }
        if ship.keptStash != nil { steps.append((String(localized: "Restore What You Kept"), .restore)) }
        if !ship.remote.isEmpty { steps.append((String(localized: "Fetch from \(ship.remote)"), .fetch)) }
        if ship.baseNew > 0, ship.step != "update" {
            steps.append((String(localized: "Rebase onto \(Onward.plain(ship.baseFrom.isEmpty ? ship.base : ship.baseFrom))…"), .rebase))
        }
        if ship.files > 0 { steps.append((String(localized: "Discard All Changes…"), .discard)) }
        return steps
    }

    private func onwardFirst(_ ship: ShipStatus) {
        switch ship.step {
        case "pull": onward(.pull)
        case "update": onward(.update)
        case "continue": onward(.continue)
        case "replace": onward(.replace)
        default: break
        }
    }

    /// Asks the computer for the step's preview, then takes it: at once for
    /// pull, update and a continue that runs no hooks; after a question for
    /// abort, discard and a continue that does.
    private func onward(_ step: OnwardStep) {
        guard let item, !busy else { return }
        let id = item.id.word
        busy = true
        result = nil
        discarded = nil
        Task {
            defer { busy = false }
            switch step {
            case .fetch:
                switch await host.projectAnswer(["fetch", id]) {
                case .success(let answer): result = answer["message"]?.string
                case .failure(let refusal): issue = refusal.words
                }
                refresh(github: true)
                return
            case .restore:
                if let stash = ship?.keptStash { await restoring(stash) }
                return
            default: break
            }
            let asked = await host.projectAnswer([step.words, id])
            guard case .success(let preview) = asked else {
                if case .failure(let refusal) = asked { issue = refusal.words }
                return
            }
            guard let key = preview["key"]?.string else { return }
            let operation = Onward.operationWord(preview["operation"]?.string ?? "merge")
            let yes = [step.words, id, key] + (step == .rebase ? ["rebase"] : [])
            switch step {
            case .rebase:
                let base = Onward.plain(ship?.baseFrom.isEmpty == false ? ship?.baseFrom ?? "" : ship?.base ?? "")
                asking = OnwardQuestion(
                    step: step, words: yes, title: String(localized: "Rebase onto \(base)?"),
                    message: String(localized: "This branch's commits are made again on top of \(base). Where they conflict, it pauses and says so."),
                    button: String(localized: "Rebase"))
            case .replace:
                // As the window asks: how many commits of the remote it
                // takes the place of, and only where the remote stood then.
                let lease = preview["lease"]?.string ?? ""
                let remote = [preview["remote"]?.string, preview["target"]?.string].compactMap { $0 }
                    .joined(separator: "/")
                let count = preview["replacing"]?.int ?? 0
                guard preview["replaces"]?.bool == true, !lease.isEmpty else {
                    await finish(yes)
                    return
                }
                asking = OnwardQuestion(
                    step: step, words: yes + ["replace", lease],
                    title: String(localized: "Replace \(remote)?"),
                    message: count == 1
                        ? String(localized: "The push takes the place of 1 commit on \(remote) that this branch no longer has. It stays only where someone else has it.")
                        : String(localized: "The push takes the place of \(count) commits on \(remote) that this branch no longer has. They stay only where someone else has them."),
                    button: String(localized: "Push and Replace"))
            case .continue where preview["hooks"]?.bool == true:
                asking = OnwardQuestion(
                    step: step, words: yes, title: String(localized: "Continue the \(operation)?"),
                    message: String(localized: "The repository's hooks run on \(fleet.computerName(host)) as it commits."),
                    button: String(localized: "Continue"))
            case .abort:
                asking = OnwardQuestion(
                    step: step, words: yes, title: String(localized: "Abort the \(operation)?"),
                    message: String(
                        localized: "The branch goes back to before it began. The files settled meanwhile go back with it."),
                    button: String(localized: "Abort"))
            case .discard:
                let paths = preview["paths"]?.strings ?? []
                let named = paths.prefix(6).joined(separator: "\n") + (paths.count > 6 ? "\n…" : "")
                asking = OnwardQuestion(
                    step: step, words: yes,
                    title: paths.count == 1
                        ? String(localized: "Discard 1 File?") : String(localized: "Discard \(paths.count) Files?"),
                    message: named + "\n\n"
                        + String(localized: "They are kept in Git's stash first, and Undo brings them back."),
                    button: String(localized: "Discard"))
            default:
                await finish(yes)
            }
        }
    }

    private func answer(_ question: OnwardQuestion) {
        asking = nil
        busy = true
        Task {
            defer { busy = false }
            // What changed while it was asked is asked again, as it is now.
            if await finish(question.words) {
                busy = false
                onward(question.step)
            }
        }
    }

    /// Takes a step with its key, and says what it did; true where the
    /// workspace or its remote changed since the preview.
    @discardableResult private func finish(_ words: [String]) async -> Bool {
        var changed = false
        switch await host.projectAnswer(words) {
        case .success(let answer):
            result = answer["message"]?.string
            if words.first == "discard" { discarded = answer["kept"]?.string }
        case .failure(let refusal):
            changed = refusal.words.contains("changed since the preview") || refusal.words.contains("changed while you were asked")
            if changed { result = refusal.words } else { issue = refusal.words }
        }
        refresh(github: words.first == "pull" || words.first == "push")
        return changed
    }

    /// Amend Last Commit…: the last commit's words to change, with what is
    /// staged now.
    private func amend() {
        guard let item, !busy else { return }
        busy = true
        Task {
            defer { busy = false }
            switch await host.projectAnswer(["amend", item.id.word]) {
            case .success(let preview):
                guard let key = preview["key"]?.string else { return }
                amending = AmendDraft(
                    id: key, message: preview["message"]?.string ?? "", on: preview["on"]?.string ?? "",
                    paths: preview["paths"]?.strings ?? [])
            case .failure(let refusal): issue = refusal.words
            }
        }
    }

    /// Switch Branch…: the branches to go to, the files coming along.
    private func switchBranch() {
        guard let item, !busy else { return }
        busy = true
        Task {
            defer { busy = false }
            switch await host.projectAnswer(["branches", item.id.word]) {
            case .success(let answer):
                guard let key = answer["key"]?.string else { return }
                switching = BranchChoice(
                    id: key, current: answer["current"]?.string ?? "", changed: answer["changed"]?.bool ?? false,
                    local: Array((answer["local"]?.strings ?? []).prefix(300)),
                    remote: Array((answer["remote"]?.strings ?? []).prefix(300)))
            case .failure(let refusal): issue = refusal.words
            }
        }
    }

    private func settle(_ path: String, _ how: String) {
        guard let item, !busy else { return }
        busy = true
        Task {
            defer { busy = false }
            switch await host.projectAnswer(["resolve", item.id.word]) {
            case .success(let preview):
                guard let key = preview["key"]?.string else { return }
                await finish(["resolve", item.id.word, key, how, path])
            case .failure(let refusal): issue = refusal.words
            }
        }
    }

    private func restore(_ stash: String) {
        guard !busy else { return }
        busy = true
        Task {
            defer { busy = false }
            await restoring(stash)
        }
    }

    private func restoring(_ stash: String) async {
        guard let item else { return }
        switch await host.projectAnswer(["restore", item.id.word, stash]) {
        case .success(let answer):
            result = answer["message"]?.string
            discarded = nil
        case .failure(let refusal): issue = refusal.words
        }
        refresh()
    }

    /// The conflict, as a message in the field of the workspace's chat, to
    /// be read before it is sent; copied where it has none.
    private func hand(_ paused: ShipStatus.Paused) {
        let words = Onward.conflictWords(paused, branch: ship?.branch ?? "")
        let chats = host.projects.row(for: terminal.id)?.terminals.compactMap { host.terminals[$0] }
            .filter { $0.chatID != nil } ?? []
        if let chat = chats.first {
            let feed = chat.chatFeed()
            feed.draft = feed.draft.isEmpty ? words : feed.draft + "\n\n" + words
            feed.typed()
            fleet.panel = nil
            fleet.select(host, chat.id)
        } else {
            UIPasteboard.general.string = words
            result = String(localized: "Copied: this workspace has no chat to put it in.")
        }
    }

    // MARK: Reading

    private func refresh(github: Bool = false) {
        if let item { host.projects.ship(item, on: host, refresh: github) }
        revision = UUID()
    }

    private func load() async {
        let token = revision
        failure = nil
        do {
            guard host.online, host.terminals[terminal.id] === terminal else { throw BridgeFailure.disconnected }
            let path = folder
            let fresh: Repository
            if host.directDestination != nil || host.profile.mode == .moonship, let bridge = host.bridge {
                fresh = try await bridge.repository(terminal: terminal.id, in: path)
            } else {
                guard let session = host.ssh else { throw BridgeFailure.disconnected }
                fresh = try await session.repository(in: path)
            }
            guard token == revision, !Task.isCancelled else { return }
            repo = fresh
            if ship?.commits == nil { await readCommits(path) }
            if ship?.changes == nil { await count(fresh) }
        } catch {
            if token == revision && !Task.isCancelled { failure = error.localizedDescription }
        }
    }

    /// The commits of this branch since its base: the newest of HEAD down to
    /// the tip of the base, or of its `origin/` copy. The computer sends no
    /// list of them with `ship`.
    private func readCommits(_ path: String) async {
        guard let ship, !ship.base.isEmpty, ship.branch != ship.base, let bridge = host.bridge,
            let history = try? await bridge.history(terminal: terminal.id, in: path)
        else {
            commits = []
            return
        }
        let base = Self.plain(ship.base)
        let tips = Set(history.branches.filter { [base, "origin/" + base, ship.base].contains($0.name) }.map(\.short))
        if let end = history.commits.firstIndex(where: { tips.contains($0.short) }) {
            commits = Array(history.commits.prefix(end))
        } else {
            commits = ship.published ? [] : Array(history.commits.prefix(ship.ahead))
        }
        if let tip = history.branches.first(where: { $0.name == ship.base || $0.name == base }), !commits.isEmpty,
            let range = try? await bridge.compare(tip, terminal: terminal.id, in: path)
        {
            branchTotal = await total(range, bridge: bridge)
        } else {
            branchTotal = nil
        }
    }

    /// Lines of each file, counted from its patch, a few at a time.
    private func count(_ repo: Repository) async {
        guard let bridge = host.bridge, repo.usesBridge else { return }
        for file in files.prefix(40) where counts[file.path] == nil {
            guard !Task.isCancelled else { return }
            if let patch = try? await bridge.preview(file.entry, in: repo),
                let parsed = try? ReviewPatch(patch.text, untracked: false)
            {
                counts[file.path] = (parsed.additions, parsed.deletions)
            }
        }
    }

    private func total(_ range: Repository, bridge: Bridge) async -> (Int, Int)? {
        guard range.changes.count <= 40 else { return nil }
        var sum = (0, 0)
        for file in range.changes {
            guard let patch = try? await bridge.preview(file, in: range),
                let parsed = try? ReviewPatch(patch.text, untracked: false)
            else { return nil }
            sum.0 += parsed.additions
            sum.1 += parsed.deletions
        }
        return sum
    }

    // MARK: Words

    static func plain(_ branch: String) -> String { branch.hasPrefix("origin/") ? String(branch.dropFirst(7)) : branch }

    static func word(_ state: ShipStatus.PullRequest.State) -> LocalizedStringKey {
        switch state {
        case .open: "Open"
        case .draft: "Draft"
        case .merged: "Merged"
        case .closed: "Closed"
        }
    }

    static func word(_ checks: ShipStatus.PullRequest.Checks) -> LocalizedStringKey {
        switch checks {
        case .passing: "Checks passing"
        case .failing: "Checks failing"
        case .running: "Checks running"
        case .none: ""
        }
    }

    static func ink(_ checks: ShipStatus.PullRequest.Checks) -> Color {
        switch checks {
        case .passing: Ink.done
        case .failing: Ink.failed
        default: Ink.waiting
        }
    }

    /// "today" or the day, from the commit's "author · YYYY-MM-DD".
    static func age(_ detail: String) -> String {
        if detail.hasPrefix("@"), let seconds = TimeInterval(detail.dropFirst()) {
            let minutes = max(0, Int(Date().timeIntervalSince1970 - seconds) / 60)
            if minutes < 60 { return "\(max(1, minutes))m" }
            if minutes < 24 * 60 { return "\(minutes / 60)h" }
            return "\(minutes / (24 * 60))d"
        }
        guard let day = detail.split(separator: "·").last?.trimmingCharacters(in: .whitespaces),
            let date = try? Date(day + "T12:00:00Z", strategy: .iso8601)
        else { return "" }
        if Calendar.current.isDateInToday(date) { return String(localized: "today") }
        if Calendar.current.isDateInYesterday(date) { return String(localized: "yesterday") }
        return date.formatted(.dateTime.day().month(.abbreviated))
    }
}

/// The files of one commit; a tap shows what it changed in each.
private struct CommitFiles: View {
    let host: Computer
    let terminal: Terminal
    let commit: ReviewRevision
    let folder: String
    @State private var repo: Repository?
    @State private var failure: String?

    var body: some View {
        List {
            Section {
                Text(verbatim: commit.name).font(.headline)
                if !commit.short.isEmpty {
                    Text(verbatim: commit.detail + " · " + commit.short).font(.footnote)
                        .foregroundStyle(Ink.secondary)
                }
            }
            if let repo {
                ForEach(repo.changes) { file in
                    NavigationLink {
                        PatchView(
                            host: host, terminal: terminal, repo: repo, file: file, staged: false, folder: folder,
                            version: commit, refresh: {})
                    } label: {
                        Text(verbatim: ReviewSource.visible(file.path)).font(.subheadline).lineLimit(1)
                            .truncationMode(.head)
                    }
                }
            } else if let failure {
                Text(verbatim: failure).foregroundStyle(Ink.failed)
            } else {
                ProgressView()
            }
        }
        .navigationTitle(commit.short.isEmpty ? String(localized: "Commit") : commit.short)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            guard let bridge = host.bridge else { return }
            do { repo = try await bridge.compare(commit, terminal: terminal.id, in: folder) } catch {
                failure = error.localizedDescription
            }
        }
    }
}

/// Commit: the message the computer proposes, selected, and the files with
/// checkmarks, as the contract's "Choosing the files of a commit" says.
struct CommitSheet: View {
    let preview: CommitPreview
    let commit: (String, [String]?) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var message = ""
    @State private var selection: TextSelection?
    @State private var chosen = Set<String>()
    @FocusState private var focused: Bool

    var body: some View {
        let ready = !message.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !chosen.isEmpty
        VStack(alignment: .leading, spacing: 12) {
            TextField("Message", text: $message, selection: $selection, axis: .vertical)
                .lineLimit(2...6).focused($focused).padding(11)
                .background(Ink.field.opacity(0.6), in: .rect(cornerRadius: 10))
                .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(Ink.edge) }
                .accessibilityIdentifier("commit-message")
            Button {
                commit(message, preview.paths(for: chosen))
            } label: {
                Text(chosen.count == 1 ? "Commit 1 file" : "Commit \(chosen.count) files")
                    .font(.body.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 44)
                    .foregroundStyle(Ink.buttonLabel).background(Ink.button, in: .rect(cornerRadius: 12))
            }
            .buttonStyle(.plain).disabled(!ready).opacity(ready ? 1 : 0.5)
            .keyboardShortcut(.return, modifiers: .command)
            .accessibilityIdentifier("commit-confirm")
            if preview.hooks || preview.signed {
                Text(
                    preview.hooks
                        ? "Hooks run on the computer before the commit." : "The commit is signed on the computer."
                )
                .font(.footnote).foregroundStyle(Ink.secondary)
            }
            Text("\(chosen.count) of \(preview.all.count) files").font(.footnote.weight(.semibold))
                .foregroundStyle(Ink.secondary).padding(.top, 6)
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(preview.all, id: \.self) { path in
                        Button {
                            guard preview.choosable else { return }
                            if chosen.contains(path) { chosen.remove(path) } else { chosen.insert(path) }
                        } label: {
                            HStack(spacing: 10) {
                                Image(systemName: chosen.contains(path) ? "checkmark.square.fill" : "square")
                                    .foregroundStyle(chosen.contains(path) ? Ink.working : Ink.tertiary)
                                    .font(.system(size: 17))
                                Text(verbatim: (path as NSString).lastPathComponent).lineLimit(1)
                                let folder = (path as NSString).deletingLastPathComponent
                                if !folder.isEmpty {
                                    Text(verbatim: folder).font(.caption).foregroundStyle(Ink.tertiary).lineLimit(1)
                                }
                                Spacer(minLength: 0)
                            }
                            .font(.subheadline).frame(minHeight: 38).contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(chosen.contains(path) ? .isSelected : [])
                        .accessibilityIdentifier("commit-file-" + path)
                    }
                }
            }
        }
        .padding(.horizontal, 18).padding(.top, 8)
        .navigationTitle(preview.branch).navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel", systemImage: "xmark") { dismiss() }.keyboardShortcut(.cancelAction)
            }
        }
        .tint(.primary)
        .presentationDetents([.medium, .large])
        .onAppear {
            chosen = preview.proposed
            message = preview.message ?? ""
            selection = TextSelection(range: message.startIndex..<message.endIndex)
            focused = true
        }
    }
}

/// Pull request: title, text, draft, into the base.
struct PullRequestSheet: View {
    let preview: PullRequestPreview
    let repo: String
    let open: (String, String, Bool) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var text = ""
    @State private var draft = false
    @FocusState private var focused: Bool

    var body: some View {
        let ready =
            !title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && title.utf8.count <= 512
            && !title.contains("\n") && text.utf8.count <= 24_576
        VStack(alignment: .leading, spacing: 0) {
            TextField("Title", text: $title).font(.headline).focused($focused).padding(.vertical, 8)
                .accessibilityIdentifier("pull-request-title")
            Divider()
            TextEditor(text: $text).font(.body).scrollContentBackground(.hidden).frame(minHeight: 140)
                .padding(.top, 6).accessibilityIdentifier("pull-request-body")
            ChipFlow(spacing: 8) {
                Label(repo, systemImage: "shippingbox").lineLimit(1)
                    .padding(.horizontal, 11).frame(minHeight: 34).background(Ink.chip, in: .rect(cornerRadius: 10))
                Label("into \(ChangesView.plain(preview.base))", systemImage: "arrow.triangle.branch").lineLimit(1)
                    .padding(.horizontal, 11).frame(minHeight: 34).background(Ink.chip, in: .rect(cornerRadius: 10))
                Toggle("Draft", isOn: $draft).toggleStyle(GreenSwitch()).fixedSize()
                    .padding(.horizontal, 11).frame(minHeight: 34).background(Ink.chip, in: .rect(cornerRadius: 10))
            }
            .font(.subheadline).labelStyle(ChipLabel())
            Button {
                open(title.trimmingCharacters(in: .whitespacesAndNewlines), text, draft)
            } label: {
                Label("Open pull request", systemImage: "arrow.triangle.pull").font(.body.weight(.semibold))
                    .frame(maxWidth: .infinity, minHeight: 46)
                    .foregroundStyle(Ink.buttonLabel).background(Ink.button, in: .rect(cornerRadius: 12))
            }
            .buttonStyle(.plain).disabled(!ready).opacity(ready ? 1 : 0.5).padding(.top, 14)
            .keyboardShortcut(.return, modifiers: .command)
            .accessibilityIdentifier("pull-request-open")
        }
        .padding(.horizontal, 18).padding(.bottom, 12)
        .navigationTitle("Pull request").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel", systemImage: "xmark") { dismiss() }.keyboardShortcut(.cancelAction)
            }
        }
        .tint(.primary)
        .presentationDetents([.large])
        .onAppear {
            title = preview.title
            text = preview.body
            draft = preview.draft
            focused = true
        }
    }
}

private struct ChipLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 6) {
            configuration.icon.foregroundStyle(Ink.secondary)
            configuration.title
        }
    }
}

/// The last commit to amend: its words, and what goes into it.
struct AmendDraft: Identifiable {
    let id: String
    let message, on: String
    let paths: [String]
}

/// The branches to switch to, as the computer listed them.
struct BranchChoice: Identifiable {
    let id: String
    let current: String
    let changed: Bool
    let local, remote: [String]
}

/// Amend Last Commit: its message, to change, and the files staged now
/// that go into it.
private struct AmendSheet: View {
    let draft: AmendDraft
    let amend: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var message = ""

    var body: some View {
        Form {
            Section {
                TextField("Message", text: $message, axis: .vertical).lineLimit(3...12)
                    .accessibilityIdentifier("amend-message")
            } header: {
                Text("Message")
            } footer: {
                Text(draft.paths.isEmpty
                    ? "Only its message changes: nothing is staged."
                    : "The \(draft.paths.count) staged files go into it too.")
            }
        }
        .navigationTitle("Amend Last Commit").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                Button("Amend") { amend(message) }
                    .disabled(message.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .onAppear { if message.isEmpty { message = draft.message } }
    }
}

/// Switch Branch: this repository's branches, the changed files carried
/// along, or a new branch from here.
private struct BranchSheet: View {
    let choice: BranchChoice
    let pick: (String, Bool) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var new = ""

    var body: some View {
        List {
            if choice.changed {
                Text("The changed files come along to the branch you choose.").foregroundStyle(Ink.secondary)
            }
            Section("New branch") {
                HStack {
                    TextField("Name", text: $new).textInputAutocapitalization(.never).autocorrectionDisabled()
                    Button("Make and Switch") { pick(new.trimmingCharacters(in: .whitespaces), true) }
                        .disabled(new.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
            Section("On this computer") {
                ForEach(choice.local, id: \.self) { row($0) }
            }
            if !choice.remote.isEmpty {
                Section("On the remote") {
                    ForEach(choice.remote, id: \.self) { row($0) }
                }
            }
        }
        .navigationTitle("Switch Branch").navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
    }

    private func row(_ branch: String) -> some View {
        Button {
            pick(branch, false)
        } label: {
            HStack {
                Text(verbatim: branch).lineLimit(1).truncationMode(.middle)
                Spacer()
                if branch == choice.current { Image(systemName: "checkmark").accessibilityLabel("Current") }
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(branch == choice.current)
    }
}
