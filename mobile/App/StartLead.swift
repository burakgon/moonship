import MoonshipBridge
import SwiftUI

/// How new work begins, and under that what it is in and where. The same
/// lines stand in the same place for each of the three ways, so that nothing
/// moves from one to the next, and one sentence says what there is to say.
struct StartLead: View {
    let now: StartNow
    /// The keyboard leaves the page no more than a line for all of it.
    let low: Bool
    /// It leaves little more than that needs: what is under it needs the air.
    var tight = false
    var naming: FocusState<Bool>.Binding
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let large = type.isAccessibilitySize
        let layout =
            low
            ? AnyLayout(HStackLayout(spacing: Measure.gap))
            : AnyLayout(VStackLayout(alignment: .leading, spacing: large ? 14 : tight ? 8 : 20))
        layout {
            StartKinds(now: now, menu: large || low)
            StartWhat(now: now, low: low, tight: tight, naming: naming)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The three ways to begin, all in sight; in the largest type, and where the
/// page is low, one menu of them. A conversation has the two that are a project.
private struct StartKinds: View {
    let now: StartNow
    let menu: Bool
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme

    private var chosen: StartScene.Kind { now.kind }
    private var all: [StartScene.Kind] { now.turning == nil ? StartScene.Kind.allCases : [.project, .new] }

    var body: some View {
        if menu {
            Menu {
                Picker(selection: Binding(get: { chosen }, set: { fleet.choose(kind: $0) })) {
                    ForEach(all, id: \.self) { Text(verbatim: StartWords.kind($0)).tag($0) }
                } label: {
                    EmptyView()
                }
                .pickerStyle(.inline)
            } label: {
                HStack(spacing: 6) {
                    Text(verbatim: StartWords.kind(chosen)).lineLimit(1).minimumScaleFactor(0.7)
                    StartArrow()
                }
                .font(.subheadline.weight(.semibold))
                .padding(.horizontal, 14).frame(minHeight: 36).background(Plane.field, in: .capsule)
                .padding(.vertical, 4).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("new-workspace-kind")
        } else {
            HStack(spacing: 0) {
                ForEach(all, id: \.self) { kind in part(kind) }
            }
            .padding(.horizontal, 2)
            .background(Capsule().fill(Plane.field).padding(.vertical, 4))
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("new-workspace-kind")
        }
    }

    private func part(_ kind: StartScene.Kind) -> some View {
        let on = kind == chosen
        return Button {
            fleet.choose(kind: kind)
        } label: {
            Text(verbatim: StartWords.kind(kind)).font(.footnote.weight(on ? .semibold : .medium))
                .lineLimit(1).minimumScaleFactor(0.6)
                .foregroundStyle(on ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary))
                .padding(.horizontal, 6).frame(maxWidth: .infinity, minHeight: 32)
                .background { if on { Capsule().fill(theme.isDark ? .primary.opacity(0.16) : Color.white) } }
                .padding(.vertical, 6).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityIdentifier("new-workspace-kind-" + kind.rawValue)
    }
}

/// The small arrow of what opens more to choose from.
struct StartArrow: View {
    var body: some View {
        Image(systemName: "chevron.down").font(.caption2.weight(.bold)).imageScale(.small)
            .foregroundStyle(.secondary).accessibilityHidden(true)
    }
}

/// What it is in: the project, the name of a new one, or the computer where
/// it is in none; under it the computer, the folder, and what is so of it.
private struct StartWhat: View {
    let now: StartNow
    let low: Bool
    let tight: Bool
    var naming: FocusState<Bool>.Binding
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type

    private var draft: StartDraft { now.draft }
    /// Nothing is chosen yet, so it is on no computer; a conversation is on its own.
    private var nothing: Bool { if case .nothing = now.goal { now.turning == nil } else { false } }

    var body: some View {
        let large = type.isAccessibilitySize
        HStack(alignment: .top, spacing: 14) {
            if !large, !low { StartTile(now: now).padding(.leading, 2).padding(.top, 5) }
            let layout =
                low
                ? AnyLayout(HStackLayout(spacing: Measure.gap))
                : AnyLayout(VStackLayout(alignment: .leading, spacing: 0))
            layout {
                what
                if now.kind != .none, !nothing { StartComputer(now: now, low: low) }
                if !low {
                    StartFolderLine(now: now)
                    StartSentence(now: now, keeps: !tight).padding(.top, 1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    @ViewBuilder private var what: some View {
        switch now.kind {
        case .project:
            Button {
                fleet.panel = .startFrom(.list)
            } label: {
                let title = now.computer.flatMap { now.title(on: $0) }
                name(title ?? String(localized: "Choose a Project"), faint: title == nil)
            }
            .buttonStyle(.plain)
            .accessibilityHint(
                now.turning == nil
                    ? Text("Shows your projects, folders and repositories") : Text("Shows your projects and folders")
            )
            .accessibilityIdentifier("new-workspace-name")
        case .new:
            if let turning = now.turning, now.turnOwn != nil || turning.neither { owns(turning) } else { field }
        case .none:
            Menu {
                StartComputers(now: now)
            } label: {
                name(now.computer.map(fleet.computerName) ?? "")
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Computer"))
            .accessibilityValue(Text(verbatim: now.computer.map(fleet.computerName) ?? ""))
            .accessibilityIdentifier("new-workspace-computer")
        }
    }

    /// The folder that a conversation has, with the others behind its name.
    @ViewBuilder private func owns(_ turning: Turning) -> some View {
        if let own = now.turnOwn, turning.look?.own.count == 1 {
            name(own.name, opens: false).accessibilityIdentifier("new-workspace-name")
        } else {
            Menu {
                TurnFolders(turning: turning)
            } label: {
                name(now.turnOwn?.name ?? String(localized: "Choose a Folder"), faint: now.turnOwn == nil)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("new-workspace-name")
        }
    }

    private func name(_ words: String, faint: Bool = false, opens: Bool = true) -> some View {
        HStack(spacing: Measure.gap) {
            Text(verbatim: ReviewSource.visible(words)).font(.title3.weight(.semibold))
                .lineLimit(type.isAccessibilitySize && !low ? 2 : 1).truncationMode(.middle).minimumScaleFactor(0.8)
                .foregroundStyle(faint ? AnyShapeStyle(Ink.secondary) : AnyShapeStyle(.primary))
            if opens { StartArrow() }
        }
        .frame(minHeight: 34).contentShape(.rect)
    }

    private var field: some View {
        let words = now.goals.new.name
        return TextField(
            text: Binding(
                get: { words }, set: { now.turning?.write(name: $0) ?? draft.write(name: $0) }),
            prompt: Text("Project Name").foregroundStyle(Ink.tertiary)
        ) {
            Text("Project Name")
        }
        .literalInput().focused(naming).submitLabel(now.turning == nil ? .next : .done)
        .onSubmit { fleet.namedNewWork() }
        .disabled(draft.sent != nil || now.turning?.going == true)
        .font(.title3.weight(.semibold))
        .padding(.horizontal, 10).frame(minHeight: 34)
        .background(Plane.raised, in: .rect(cornerRadius: 11))
        .overlay {
            RoundedRectangle(cornerRadius: 11)
                .strokeBorder(
                    naming.wrappedValue ? AnyShapeStyle(Brand.blue.opacity(0.85)) : AnyShapeStyle(Plane.line),
                    lineWidth: naming.wrappedValue ? 1.2 : 0.7
                )
                .allowsHitTesting(false)
        }
        // Its letters stand over those of the lines under it.
        .padding(.leading, low ? 0 : -10).padding(.vertical, low ? 5 : 0)
        .accessibilityIdentifier("new-workspace-project-name")
    }
}

/// The project's letters; grey, with a dashed edge, what is not there yet:
/// its colour comes with the project.
private struct StartTile: View {
    let now: StartNow
    @Environment(\.colorScheme) private var scheme
    @ScaledMetric(relativeTo: .title3) private var scale: CGFloat = 1

    private var edge: CGFloat { 44 * min(scale, 1.3) }

    var body: some View {
        Group {
            switch now.kind {
            case .none:
                let dark = scheme == .dark
                sign("desktopcomputer", ink: ProjectHue.ink(3, dark: dark), fill: ProjectHue.fill(3, dark: dark))
            case .new where now.turning?.neither == true: sign("folder")
            case .new:
                let name = RepositoryPlace.isAddress(now.goals.new.name) ? "" : now.goals.new.trimmed
                if let own = now.turnOwn {
                    there(own.folder)
                } else if name.isEmpty {
                    sign("plus")
                } else {
                    soon(name)
                }
            case .project:
                switch now.goals.other {
                case .clone(let clone)?: soon(clone.place.name)
                case .coming(let coming)?: soon(coming.title)
                case .lost(let source)?: soon(source.name)
                case .folder(let folder)?: there(folder.path)
                case nil:
                    if let source = now.source, let projects = now.computer?.projects {
                        let tile = projects.tile(root: source.root)
                        ProjectTile(
                            letters: tile?.letters ?? Computer.letters(projects.projectName(for: source)),
                            hue: tile?.hue ?? 0, edge: edge)
                    } else {
                        sign("folder")
                    }
                }
            }
        }
        .accessibilityHidden(true)
    }

    /// A folder that is there, in the colour its project will have.
    private func there(_ folder: String) -> some View {
        let name = FolderPath.name(folder)
        return ProjectTile(
            letters: Computer.letters(name), hue: Computer.hues([(folder, name)])[folder] ?? 0, edge: edge)
    }

    private func sign(
        _ symbol: String, ink: Color? = nil, fill: Color? = nil
    ) -> some View {
        Image(systemName: symbol).font(.system(size: edge * 0.42, weight: .medium))
            .foregroundStyle(ink.map(AnyShapeStyle.init) ?? AnyShapeStyle(Ink.secondary))
            .frame(width: edge, height: edge)
            .background(
                fill.map(AnyShapeStyle.init) ?? AnyShapeStyle(Plane.raised), in: .rect(cornerRadius: edge * 0.29))
    }

    private func soon(_ name: String) -> some View {
        Text(verbatim: Computer.letters(name)).font(.system(size: edge * 0.4, weight: .semibold))
            .minimumScaleFactor(0.6).lineLimit(1).foregroundStyle(Ink.secondary)
            .frame(width: edge, height: edge)
            .overlay {
                RoundedRectangle(cornerRadius: edge * 0.28)
                    .strokeBorder(Color.primary.opacity(0.32), style: .init(lineWidth: 1.4, dash: [4, 3]))
            }
    }
}

/// The computer it is on, a menu of them. It stands out where it is another
/// than the one in front.
private struct StartComputer: View {
    let now: StartNow
    let low: Bool
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let name = now.computer.map(fleet.computerName) ?? ""
        Group {
            if now.turning != nil {
                // Its conversation stays there.
                line(name, far: false).accessibilityElement(children: .ignore)
            } else {
                Menu {
                    StartComputers(now: now)
                } label: {
                    line(name, far: now.computer !== fleet.current)
                }
                .buttonStyle(.plain)
            }
        }
        // A finger's height, partly in the room around it.
        .padding(.vertical, -8)
        .accessibilityLabel(Text("Computer"))
        .accessibilityValue(Text(verbatim: name))
        .accessibilityIdentifier("new-workspace-computer")
    }

    private func line(_ name: String, far: Bool) -> some View {
        HStack(spacing: 6) {
            Image(systemName: "desktopcomputer").font(.footnote).foregroundStyle(Ink.secondary)
                .accessibilityHidden(true)
            Text(verbatim: name).lineLimit(1).truncationMode(.middle)
                .foregroundStyle(far ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary))
            if now.turning == nil { StartArrow() }
        }
        .font(.subheadline)
        .frame(minHeight: 25).padding(.vertical, 8).contentShape(.rect)
    }
}

/// The folder it goes on in; of what is made or cloned the one that is made,
/// which can be put somewhere else.
private struct StartFolderLine: View {
    let now: StartNow
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type

    /// Where the folder goes, where that can be said here.
    private var slot: (parent: String, leaf: String)? {
        switch (now.goals.kind, now.goals.other) {
        case (.new, _) where now.turnOwn != nil || now.turning?.neither == true: nil
        case (.new, _): now.newFolder.map { (now.short($0.parent), $0.leaf ?? "…") }
        case (.project, .clone(let clone)?): now.cloneFolder(of: clone).map { (now.short($0.parent), $0.leaf) }
        default: nil
        }
    }

    var body: some View {
        let sentence = now.scene.says.sentence
        // What was written is no name: where it would go is not said.
        if sentence == .repository || sentence == .address {
            Text(verbatim: " ").font(.subheadline).frame(minHeight: 24).accessibilityHidden(true)
        } else if let slot {
            Button {
                fleet.panel = .startFrom(.path)
            } label: {
                // Whole where it fits; else both are cut in their middle, each only as far as it has to.
                ViewThatFits(in: .horizontal) {
                    line(slot).fixedSize()
                    line(slot)
                }
                .font(.subheadline).foregroundStyle(Ink.secondary)
                .frame(minHeight: 24).padding(.vertical, 8).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.vertical, -8)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text("Folder"))
            .accessibilityValue(Text(verbatim: slot.parent + "/" + slot.leaf))
            .accessibilityAddTraits(.isButton)
            .accessibilityIdentifier("new-workspace-path")
        } else if let path = now.path {
            Text(verbatim: ReviewSource.visible(path)).font(.subheadline).foregroundStyle(Ink.secondary)
                .lineLimit(type.isAccessibilitySize ? 2 : 1).truncationMode(.middle)
                .frame(minHeight: 24)
                .accessibilityIdentifier("new-workspace-path")
        }
    }

    private func line(_ slot: (parent: String, leaf: String)) -> some View {
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0)) : AnyLayout(HStackLayout(spacing: 4))
        return layout {
            HStack(spacing: 5) {
                Text(verbatim: ReviewSource.visible(slot.parent)).truncationMode(.middle)
                StartArrow()
            }
            Text(verbatim: "/" + ReviewSource.visible(slot.leaf)).truncationMode(.middle)
        }
        .lineLimit(1)
    }
}

/// The one sentence, how far something is, and what can be done besides.
private struct StartSentence: View {
    let now: StartNow
    /// Its line is kept while there is nothing to say: nothing moves as there is.
    let keeps: Bool
    @Environment(Fleet.self) private var fleet
    @State private var details = false

    var body: some View {
        let says = now.scene.says
        let words = now.says ?? ""
        VStack(alignment: .leading, spacing: 10) {
            if keeps || !words.isEmpty {
                Text(verbatim: words.isEmpty ? " " : words).font(.subheadline)
                    .foregroundStyle(says.bad ? AnyShapeStyle(Ink.failedText) : AnyShapeStyle(Ink.secondary))
                    .fixedSize(horizontal: false, vertical: true).frame(minHeight: 24, alignment: .leading)
                    .padding(.horizontal, 6)
                    .lights(now.draft.pointed) { words }
                    .padding(.horizontal, -6)
                    .accessibilityHidden(words.isEmpty)
                    .accessibilityIdentifier("new-workspace-says")
            }
            if says.percent != nil || !says.acts.isEmpty {
                ChipFlow(spacing: Measure.gap) {
                    if let percent = says.percent { bar(percent) }
                    ForEach(says.acts, id: \.self) { act in button(act) }
                }
            }
        }
        .onChange(of: words) { _, words in
            if !words.isEmpty { AccessibilityNotification.Announcement(words).post() }
        }
        .alert(words, isPresented: $details) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: now.detail ?? "")
        }
    }

    private func bar(_ percent: Int) -> some View {
        HStack(spacing: 10) {
            ProgressView(value: Double(min(max(percent, 0), 100)), total: 100).tint(Brand.blue).frame(width: 120)
            Text(Double(percent) / 100, format: .percent.precision(.fractionLength(0))).font(.footnote)
                .foregroundStyle(Ink.secondary).monospacedDigit()
        }
        .frame(minHeight: 32)
        .accessibilityElement(children: .combine)
    }

    private func button(_ act: StartScene.Act) -> some View {
        Button {
            if act == .details { details = true } else { fleet.act(act) }
        } label: {
            Text(verbatim: StartWords.act(act, to: now.computer.map(fleet.computerName) ?? ""))
                .font(.footnote.weight(.semibold)).lineLimit(1)
                .padding(.horizontal, 13).frame(minHeight: 32).background(Plane.field, in: .capsule)
                .padding(.vertical, 6).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.vertical, -6)
        .accessibilityIdentifier("new-workspace-act-\(act)")
    }
}

extension StartNow {
    /// What the project is called, where it is there or on its way.
    func title(on computer: Computer) -> String? {
        switch goals.other {
        case .folder(let folder)?: folder.name
        case .clone(let clone)?: clone.place.name
        case .lost(let source)?: source.name
        case .coming(let coming)?: coming.title
        case nil: source.map(computer.projects.projectName(for:))
        }
    }

    /// The page's one sentence, in words.
    var says: String? {
        let says = scene.says
        guard let sentence = says.sentence else { return nil }
        let words = StartWords.sentence(
            sentence, on: computer.map(fleet.computerName) ?? "", several: fleet.startComputers.count > 1)
        return ([words] + [TurnWords.stops(says.ends)].compactMap { $0 }).joined(separator: " ")
    }

    /// What a server or Git said of what failed.
    var detail: String? {
        guard case .clone(let clone)? = goals.other else { return nil }
        return clone.failed == nil ? look(of: clone)?.why : clone.detail
    }
}

extension Fleet {
    /// One of the three ways is pressed. A new project without a name asks
    /// for that first; else the words have the keyboard if anything had it.
    func choose(kind: StartScene.Kind) {
        if let turning = turns {
            return computers.first { $0.id == turning.computer }.map { turning.choose(kind: kind, on: $0) } ?? ()
        }
        let draft = startDraft
        draft.choose(kind: kind, on: draft.opened ?? lastWritten?.id)
        if kind == .new, draft.goals.new.trimmed.isEmpty {
            draft.askKeyboard(name: true)
        } else if draft.typing {
            draft.askKeyboard()
        }
    }

    /// Return in the name goes on to the words. Where the name will not do it
    /// stays, and the sentence that says why lights up; an address is taken
    /// as what it is.
    /// Of a conversation nothing else is written: it goes there then.
    func namedNewWork() {
        switch StartNow(self).scene.step {
        case nil where turns != nil: pressTurn()
        case nil: startDraft.askKeyboard()
        case .clone?: pressNewWork()
        default: pageDraft.point()
        }
    }
}
