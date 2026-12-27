import MoonshipBridge
import SwiftUI

/// A conversation in no project goes on in one: the page of every start, with
/// the conversation where the words of new work would be. Its computer is
/// said and cannot be another. The system's own way back leaves it as it was.
struct TurnIntoProject: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    /// What it shows while it goes away, once nothing is chosen any more.
    @State private var last: Turning?

    var body: some View {
        let turning = fleet.turning.flatMap { $0.computer == host.id && $0.terminal == terminal.id ? $0 : nil } ?? last
        ZStack {
            if let turning {
                TurnChoices(host: host, terminal: terminal, turning: turning)
                    .onAppear { last = turning }
                    // Asked for once more it begins once more.
                    .id(ObjectIdentifier(turning))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .navigationTitle("Turn into Project").navigationBarTitleDisplayMode(.inline)
        .accessibilityElement(children: .contain).accessibilityIdentifier("turn-into-project")
    }
}

/// "Turn into Project…" of a conversation in no project, in its menus. A shell
/// has nothing to choose: there it is done at once. What cannot be done now is
/// off, with why under it.
struct TurnItem: View {
    let host: Computer
    let terminal: TerminalID
    /// VoiceOver's actions have no words under them: what is off is not there.
    var flat = false
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let offer = fleet.turnOffer(terminal, on: host) {
            Offered(offer: offer, asks: host.talks(terminal), host: host, terminal: terminal, flat: flat).equatable()
        }
    }

    /// Kept apart from what else is told of the agent, as an open menu closes
    /// when it is built anew.
    private struct Offered: View, Equatable {
        let offer: TurnOffer
        let asks: Bool
        let host: Computer
        let terminal: TerminalID
        let flat: Bool
        @Environment(Fleet.self) private var fleet

        nonisolated static func == (a: Self, b: Self) -> Bool {
            a.offer == b.offer && a.asks == b.asks && a.host === b.host && a.terminal == b.terminal && a.flat == b.flat
        }

        private var off: String? { if case .not(let why) = offer { why } else { nil } }

        var body: some View {
            if off == nil || !flat {
                Button {
                    fleet.turn(terminal, on: host)
                } label: {
                    Label(asks ? "Turn into Project…" : "Turn into Project", systemImage: "folder.badge.plus")
                    if let off { Text(verbatim: off) }
                }
                .disabled(off != nil)
                .accessibilityIdentifier("turn-into-project-item")
            }
        }
    }
}

private struct TurnChoices: View {
    let host: Computer
    let terminal: Terminal
    let turning: Turning
    @Environment(Fleet.self) private var fleet
    @FocusState private var naming: Bool
    @State private var slow = false
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    /// How it stands is looked at anew over another connection, as the agent
    /// begins or ends, and as it was asked for.
    private struct Looking: Equatable {
        let connection: UUID?
        let status: String?
        let again: Int
    }

    private var draft: StartDraft { turning.draft }
    private var covered: Bool { fleet.panel != nil }
    /// It went to a project, or is gone: there is nothing to choose any more.
    private var over: Bool { host.projects.catalog != nil && host.projects.loose(terminal.id) == nil }

    var body: some View {
        let now = StartNow(fleet, turning: turning)
        ScrollView {
            VStack(alignment: .leading, spacing: 26) {
                if turning.look != nil {
                    StartLead(now: now, low: false, naming: $naming)
                    TurnCard(now: now, turning: turning, host: host, terminal: terminal)
                } else if let why = draft.problem {
                    Text(verbatim: TurnWords.told(why)).foregroundStyle(Ink.failedText)
                        .accessibilityIdentifier("new-workspace-says")
                } else if now.scene.step == .connect {
                    Text(verbatim: now.says ?? "").foregroundStyle(Ink.secondary)
                } else {
                    ProgressView().frame(maxWidth: .infinity).padding(.top, 60)
                }
            }
            .padding(.top, 10).padding(.bottom, 20).padding(.horizontal, Measure.edge)
            .frame(maxWidth: measure + 2 * Measure.edge, alignment: .leading).frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        .pageFoot { TurnFoot(now: now, turning: turning) }
        .tint(.primary)
        .disabled(turning.going)
        .onChange(of: naming) { _, on in if on || !covered { draft.types(on, name: on) } }
        .onChange(of: covered) { _, covered in if !covered, draft.typing { draft.askAgain() } }
        .task(id: draft.asked) {
            if draft.typing, !covered, now.kind == .new, turning.look != nil { naming = true }
        }
        .task(
            id: Looking(
                connection: host.canInteract ? host.connectionID : nil,
                status: host.facts[terminal.id]?.attentionStatus, again: turning.again)
        ) {
            await fleet.look(at: turning, on: host)
        }
        .onChange(of: over) { _, over in if over, !turning.going { leave() } }
        .modifier(StartReads(now: now, slow: $slow))
        .modifier(StartAsks(now: now))
        .modifier(StartQuestions(now: now))
    }

    private func leave() { if fleet.turns === turning { fleet.closePages() } }
}

/// The conversation, and what becomes of it; under it the two places it can
/// go to.
private struct TurnCard: View {
    let now: StartNow
    let turning: Turning
    let host: Computer
    let terminal: Terminal
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var sign: CGFloat = 20

    var body: some View {
        let places = now.halves
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                AgentTile(agent: AgentName.maker(terminal.facts)?.program, size: sign, bare: true)
                    .alignmentGuide(.firstTextBaseline) { $0[.bottom] - $0.height * 0.2 }
                VStack(alignment: .leading, spacing: 3) {
                    Text(verbatim: terminal.called).font(.callout.weight(.semibold)).lineLimit(2)
                    Text(verbatim: TurnWords.along(now.goes, agent: AgentName.title(turning.look?.agent ?? "")))
                        .font(.subheadline).foregroundStyle(Ink.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("turn-goes")
                }
            }
            .padding(.horizontal, 16).padding(.vertical, 14)
            .accessibilityElement(children: .combine)
            if !places.isEmpty {
                Divider()
                StartPlaces(places: places, form: StartPlaces.Form.all(in: type)[0], bare: true).padding(8)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .overlay { RoundedRectangle(cornerRadius: 22).strokeBorder(Ink.edge) }
    }
}

/// The folders that a conversation has: where it works, and those it made.
struct TurnFolders: View {
    let turning: Turning
    /// Another one is offered too.
    var fresh = false
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let own = turning.look?.own ?? []
        part("Where it works now", own.filter(\.works))
        part("Made in this conversation", own.filter { !$0.works })
        if fresh {
            Divider()
            Button("New Folder", systemImage: "plus") { fleet.become(nil) }
        }
    }

    @ViewBuilder private func part(_ title: LocalizedStringKey, _ folders: [TurnLook.Own]) -> some View {
        if !folders.isEmpty {
            Section(title) {
                ForEach(folders) { own in
                    Toggle(isOn: Binding(get: { turning.own == own.folder }, set: { _ in fleet.become(own.folder) })) {
                        Text(verbatim: ReviewSource.visible(own.name))
                        Text(verbatim: ReviewSource.visible(short(own.parent)))
                    }
                }
            }
        }
    }

    private func short(_ path: String) -> String {
        fleet.computers.first { $0.id == turning.computer }.map { fleet.short(path, on: $0) } ?? path
    }
}

/// The page's one button: it does it, or leads to what is missing.
private struct TurnFoot: View {
    let now: StartNow
    let turning: Turning
    @Environment(Fleet.self) private var fleet
    @Environment(\.footMargin) private var margin
    @Environment(\.footDrop) private var drop

    var body: some View {
        let scene = now.scene
        // Before it is known how the conversation stands there is nothing to press.
        let step =
            turning.look == nil && scene.step == nil ? (turning.draft.problem == nil ? nil : .tryAgain) : scene.step
        SwiftUI.Group {
            if let step {
                missing(step)
            } else if turning.look != nil {
                let words = turning.going ? StartWords.goes(scene.verb) : StartWords.verb(scene.verb)
                MainAction(Text(verbatim: words), busy: turning.going) { fleet.pressTurn() }
                    .keyboardShortcut(.return, modifiers: .command)
            }
        }
        .accessibilityIdentifier("start-workspace")
    }

    /// Grey, and never dim: it can be pressed.
    private func missing(_ step: StartScene.Step) -> some View {
        SwiftUI.Group {
            if step == .chooseFolder {
                Menu {
                    TurnFolders(turning: turning, fresh: true)
                } label: {
                    face(step)
                }
            } else {
                Button {
                    fleet.go(on: step, now)
                } label: {
                    face(step)
                }
                .keyboardShortcut(.return, modifiers: .command)
                .disabled(step == .connecting)
            }
        }
        .buttonStyle(.bordered).buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
        .background(Plane.ground, in: .capsule)
        .frame(maxWidth: .infinity)
        .padding(.horizontal, margin ?? Measure.margin).padding(.top, 6).padding(.bottom, drop)
    }

    private func face(_ step: StartScene.Step) -> some View {
        HStack(spacing: Measure.gap) {
            if step == .connecting { ProgressView().controlSize(.small) }
            Text(verbatim: StartWords.step(step)).lineLimit(2).minimumScaleFactor(0.7).multilineTextAlignment(.center)
        }
        .frame(maxWidth: 360, minHeight: 34)
    }
}

/// Where a conversation goes on since it has a project, what stayed behind,
/// and the way back: under what was said in its chat, over its Terminal.
struct MovedLine: View {
    let host: Computer
    let terminal: TerminalID
    let folder, from: String
    /// Files it made in the folder it was in.
    let stayed: [String]
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    var body: some View {
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: Measure.gap))
            : AnyLayout(HStackLayout(spacing: Measure.gap))
        layout {
            HStack(alignment: .firstTextBaseline, spacing: ChatType.gap) {
                Image(systemName: "folder").chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
                    .frame(width: mark).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Goes on in").foregroundStyle(Ink.secondary)
                    Text(verbatim: ReviewSource.visible(fleet.short(folder, on: host))).lineLimit(2)
                        .truncationMode(.middle)
                    if !stayed.isEmpty {
                        let from = from.isEmpty ? "~" : fleet.short(from, on: host)
                        Text(verbatim: ReviewSource.visible(TurnWords.stayed(stayed, in: from)))
                            .foregroundStyle(Ink.secondary)
                    }
                }
                .chatFont(size: ChatType.line).fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("turned-into")
            Button("Undo") { fleet.turnBack(terminal, on: host) }
                .buttonStyle(PlainAnswer()).chatFont(size: ChatType.line, weight: .semibold).fixedSize()
                .disabled(!host.canInteract || fleet.turningBack.contains(WorkRoute(.project, terminal, on: host)))
                .accessibilityIdentifier("turn-back")
        }
    }
}
