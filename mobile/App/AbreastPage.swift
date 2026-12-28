import MoonshipBridge
import SwiftUI

// One task that several agents were given (0.53): what came of each beside the others, and keeping the work of one.
// The others are named with what they hold and asked about once; then they are put away as any workspace is, out of
// the list with all of their files and branches. Undo brings them back.

/// One of them as the page has it.
struct AbreastShown: Identifiable, Equatable {
    enum Said: Equatable { case last(ChatLast), not(String) }

    let id: String
    let name: String
    var changed: AbreastOne.Changed?
    /// What they changed was told.
    var isCounted = false
    var state = WorkspaceState.quiet
    var terminal: TerminalID?
    var said: Said?

    /// "2 files · +3 −1".
    var changes: String? { isCounted ? Self.words(changed) : nil }

    static func words(_ changed: AbreastOne.Changed?) -> String {
        guard let changed else { return String(localized: "What it changed can’t be told here") }
        guard changed.files > 0 else { return String(localized: "Nothing changed") }
        let files = changed.files == 1 ? String(localized: "1 file") : String(localized: "\(changed.files) files")
        return "\(files) · +\(changed.added) −\(changed.removed)"
    }

    /// What the question says of one of the others.
    var holds: String {
        let what = "\(ReviewSource.visible(name)): \(Self.words(changed))."
        switch state {
        case .working: return what + " " + String(localized: "It is still working and goes on.")
        case .waiting: return what + " " + String(localized: "It asks you something.")
        default: return what
        }
    }

    /// What these names begin with alike, and how each goes on: "Login fix" of "Login fix · Claude" and
    /// "Login fix · Codex". Where they were given other names since, each stays whole.
    static func apart(_ names: [String]) -> (title: String, whos: [String]) {
        let split = names.map { $0.range(of: " · ", options: .backwards) }
        let heads = zip(names, split).compactMap { name, at in at.map { String(name[..<$0.lowerBound]) } }
        guard let first = heads.first, heads.count == names.count, heads.allSatisfy({ $0 == first }) else {
            return (String(localized: "Several Agents on One Task"), names)
        }
        return (first, zip(names, split).map { String($0[$1!.upperBound...]) })
    }
}

extension Projects {
    /// Those that work on the same task as the agent of this Terminal, itself among them; none where it does so alone.
    func abreast(with terminal: TerminalID) -> [ProjectWorkspace] {
        guard let key = row(for: terminal)?.workspace?.abreast else { return [] }
        let all = rows.compactMap(\.workspace).filter { $0.abreast == key }
        return all.count > 1 ? all : []
    }
}

/// What several agents did that were given one task: a list of what each changed and said last.
struct AbreastPage: View {
    let host: Computer
    let terminal: Terminal
    @State private var ones = [AbreastShown]()
    @State private var title = ""
    @State private var problem: String?
    /// The one that is to be kept, asked about.
    @State private var keeps: AbreastShown?
    @State private var isChosen = false
    @Environment(Fleet.self) private var fleet
    @PageStack private var stack

    private var works: Bool { ones.contains { $0.state == .working } }

    var body: some View {
        List {
            if let problem {
                VStack(alignment: .leading, spacing: 8) {
                    Text(verbatim: ChatWords.sentences(problem)).foregroundStyle(Ink.failedText)
                    Button("Try Again") { Task { await count() } }
                }
            }
            ForEach(ones) { one in
                AbreastRow(
                    one: one, agent: agent(one), chat: one.terminal == nil ? nil : { shows(one) },
                    changes: one.terminal == nil ? nil : { shows(one, .changes) }
                ) { keeps = one }
                .disabled(isChosen)
            }
            if ones.count > 1 {
                Section {
                    Button("Keep All") { choose(nil) }.accessibilityIdentifier("abreast-all").disabled(isChosen)
                } footer: {
                    Text("All of them stay, each as work of its own.")
                }
            }
        }
        .listStyle(.plain)
        .navigationTitle(Text(verbatim: title)).navigationBarTitleDisplayMode(.inline)
        .accessibilityIdentifier("abreast")
        .task { await looks() }
        .refreshable { await count() }
        .askInMiddle(
            Text("Keep “\(keeps.map { ReviewSource.visible($0.name) } ?? "")” and put the others away?"), item: $keeps,
            message: keeps.map { Text(verbatim: Self.question(ones, but: $0.id).joined(separator: "\n")) }
        ) { one in
            Button("Keep This One") { choose(one) }.accessibilityIdentifier("abreast-keep-now")
        }
    }

    static func question(_ ones: [AbreastShown], but id: String) -> [String] {
        ones.filter { $0.id != id }.map(\.holds) + [
            String(localized: "They leave the list with all of their files and branches. Nothing is deleted.")
        ]
    }

    private func agent(_ one: AbreastShown) -> String {
        one.terminal.flatMap { host.facts[$0] }.flatMap { AgentName.maker($0)?.program } ?? ""
    }

    // MARK: What came of them

    /// Its page is in sight: who works is told all the while, and what they changed is counted anew while one does.
    private func looks() async {
        follow()
        await count()
        while !Task.isCancelled {
            for id in ones.map(\.id) where !Task.isCancelled { await asks(id) }
            try? await Task.sleep(for: .seconds(8))
            guard !Task.isCancelled else { return }
            let worked = works
            let before = ones
            follow()
            // What was said last is asked for again once a turn ended.
            for n in ones.indices {
                let rested = before.first { $0.id == ones[n].id }?.state == .working && ones[n].state != .working
                if rested { ones[n].said = nil }
            }
            if worked { await count() }
        }
    }

    /// Those there are, and how they stand, the chat's own first.
    private func follow() {
        guard !isChosen else { return }
        let own = host.projects.row(for: terminal.id)?.workspace?.id.word
        let all = host.projects.abreast(with: terminal.id)
        let known = Dictionary(uniqueKeysWithValues: ones.map { ($0.id, $0) })
        title = AbreastShown.apart(all.map(\.name)).title
        let list = ListComputer(rows: [], facts: host.facts, layout: host.layout)
        ones = (all.filter { $0.id.word == own } + all.filter { $0.id.word != own }).map { item in
            var one = known[item.id.word] ?? AbreastShown(id: item.id.word, name: item.name)
            let agents = item.terminals.filter { host.terminals[$0]?.isClosing == false && !(host.facts[$0]?.status ?? "").isEmpty }
            let states = agents.map(list.state)
            one.state = [.waiting, .working].first(where: states.contains) ?? .quiet
            one.terminal = agents.first ?? item.terminals.first { host.terminals[$0]?.chatID != nil }
            return one
        }
    }

    private func count() async {
        guard let id = host.projects.row(for: terminal.id)?.workspace?.id.word else { return }
        switch await host.projectAnswer(["abreast", id]) {
        case .success(let answer):
            guard let told = AbreastOne.list(answer) else {
                problem = String(localized: "What they changed could not be read.")
                return
            }
            problem = nil
            for n in ones.indices {
                ones[n].changed = told.first { $0.id == ones[n].id }?.changed
                ones[n].isCounted = true
            }
        case .failure(let refused): problem = refused.words
        }
    }

    /// What was said last in the chat of one, over that chat's own line.
    private func asks(_ id: String) async {
        guard let one = ones.first(where: { $0.id == id }), one.said == nil else { return }
        let said: AbreastShown.Said
        if let there = one.terminal.flatMap({ host.terminals[$0] }), there.chatID != nil || there.openChat?.ready == true {
            let feed = there.chatFeed()
            feed.attach(host.bridge)
            for _ in 0..<60 where !feed.ready && !Task.isCancelled { try? await Task.sleep(for: .milliseconds(200)) }
            guard !Task.isCancelled else { return }
            do {
                let brief = try await feed.session.request(["do": "brief"], again: false)
                said =
                    ChatLast(brief: brief).map(AbreastShown.Said.last)
                    ?? .not(String(localized: "Its chat does not tell this yet: it goes on with an earlier Moonship."))
            } catch ChatFailure.refused("Nothing was said in it yet.") {
                said = .not(String(localized: "It said nothing yet."))
            } catch ChatFailure.refused(let why) {
                said = .not(ChatWords.sentences(why))
            } catch {
                return
            }
        } else {
            said = .not(String(localized: "Its conversation is not open."))
        }
        if let n = ones.firstIndex(where: { $0.id == id }) { ones[n].said = said }
    }

    // MARK: Choosing

    private func shows(_ one: AbreastShown, _ page: WorkPage? = nil) {
        guard let id = one.terminal else { return }
        stack.close()
        fleet.select(host, id)
        if let page { fleet.open(page, of: id, on: host) }
    }

    /// Keeps this one, or all of them where that is none.
    private func choose(_ one: AbreastShown?) {
        guard !isChosen, let from = one?.id ?? ones.first?.id else { return }
        isChosen = true
        let named = Set(ones.map(\.id)).subtracting([from])
        Task {
            let refused = await AbreastChoice.choose(host, terminal, from, one?.name, named: named, in: fleet)
            isChosen = false
            if let refused { problem = refused } else { stack.close() }
        }
    }
}

/// What a person chose among them, on their computer.
@MainActor enum AbreastChoice {
    /// The computer's words where it refused. The others go out of the list, but for one that came to them since and
    /// was never named to the person.
    static func choose(
        _ host: Computer, _ terminal: Terminal, _ id: String, _ name: String?, named: Set<String>, in fleet: Fleet
    ) async -> String? {
        let others: [String]
        switch await host.projectAnswer(["abreast", id, name == nil ? "apart" : "keep"]) {
        case .success(let answer): others = (answer["others"]?.strings ?? []).filter(named.contains)
        case .failure(let refused): return refused.words
        }
        var words = String(localized: "All of them stay.")
        if let name {
            for other in others { if let refused = await host.list(["archive", other]) { return refused } }
            let kept = ReviewSource.visible(name)
            words =
                switch others.count {
                case 0: String(localized: "Kept “\(kept)”.")
                case 1: String(localized: "Kept “\(kept)”. The other is archived, nothing was deleted.")
                default: String(localized: "Kept “\(kept)”. The \(others.count) others are archived, nothing was deleted.")
                }
        }
        host.projects.refresh(on: host)
        fleet.say(words, in: terminal) {
            Task {
                if name != nil { for other in others { _ = await host.list(["restore", other]) } }
                if case .failure(let refused) = await host.projectAnswer(["abreast", id, "again"]) {
                    fleet.say(ChatWords.sentences(refused.words), in: terminal)
                }
                host.projects.refresh(on: host)
            }
        }
        return nil
    }
}

/// One of them: who, how it stands, what it changed, its last tests and its last answer; then what can be done.
private struct AbreastRow: View {
    let one: AbreastShown
    let agent: String
    let chat: (() -> Void)?
    let changes: (() -> Void)?
    let keep: () -> Void
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 8) {
                    if !agent.isEmpty { AgentTile(agent: agent, size: 22, bare: true) }
                    Text(verbatim: ReviewSource.visible(one.name)).font(.headline).lineLimit(2)
                    Spacer(minLength: 4)
                    switch one.state {
                    case .working: Text("Working").foregroundStyle(Ink.secondary)
                    case .waiting: Text("Asks you").foregroundStyle(Ink.waitingText)
                    default: EmptyView()
                    }
                }
                .font(.subheadline)
                if let changes = one.changes {
                    Text(verbatim: changes).font(.subheadline).foregroundStyle(Ink.secondary)
                }
                if case .last(let last) = one.said {
                    (last.ran.map { Text(verbatim: ChatVisible.text($0)) } ?? Text("No tests ran")).font(.subheadline)
                        .foregroundStyle(last.ran != nil && !last.well ? Ink.failedText : Ink.secondary)
                }
                switch one.said {
                case .last(let last) where !last.answer.isEmpty:
                    Text(verbatim: ChatVisible.text(Self.plain(last.answer))).font(.subheadline).lineLimit(4)
                        .fixedSize(horizontal: false, vertical: true)
                case .last: if one.state.rests { Text("It said nothing yet.").font(.subheadline).foregroundStyle(Ink.secondary) }
                case .not(let why): Text(verbatim: why).font(.subheadline).foregroundStyle(Ink.secondary)
                case nil: ProgressView().controlSize(.small)
                }
            }
            .accessibilityElement(children: .combine).accessibilityIdentifier("abreast-one-" + one.id)
            // Large words stand under each other, each whole.
            let row = size.isAccessibilitySize
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: Measure.gap)) : AnyLayout(HStackLayout(spacing: Measure.gap))
            row {
                if let chat { Button("Chat", action: chat).accessibilityIdentifier("abreast-chat-" + one.id) }
                if let changes { Button("Changes", action: changes).accessibilityIdentifier("abreast-changes-" + one.id) }
                Button("Keep This One", action: keep).accessibilityIdentifier("abreast-keep-" + one.id)
            }
            .buttonStyle(PlainAnswer()).font(.subheadline.weight(.medium))
        }
        .padding(.vertical, 8)
    }

    /// Its words without their marks.
    static func plain(_ answer: String) -> String {
        ChatPiece.of(ChatMarkdown.blocks(answer)).map(\.words).joined(separator: "\n")
    }
}

extension Computer {
    /// One of several on a task is still at it, or asks something.
    func works(_ all: [ProjectWorkspace]) -> Bool {
        all.contains { item in
            projects.rows.first { $0.workspace?.id == item.id }?.terminals.contains { !state(of: $0).rests && state(of: $0) != .done } == true
        }
    }
}
