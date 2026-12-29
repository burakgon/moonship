import MoonshipBridge
import SwiftUI

/// Chooses a folder of a computer, whatever it is for. It is read over
/// Moonship's own connection: no Terminal has to be open there. As in Files,
/// a folder in it opens as a page of its own, so that going back goes up,
/// and the name in the bar leads to those over it.
struct StartFolders: View {
    let computer: UUID
    /// nil: where it begins for what it is chosen for.
    let asked: String?
    let use: FolderUse
    @Binding var way: [StartStep]
    @Environment(Fleet.self) private var fleet
    @State private var listing: FolderListing?
    @State private var query = ""
    @FocusState private var filtering: Bool
    @State private var again = 0

    private var host: Computer? { fleet.computers.first { $0.id == computer } }
    private var places: ComputerPlaces? { fleet.startDraft.facts.places[computer] }

    /// The folder itself, and those in it that are no secret of a program.
    private var rows: [FolderRow] {
        (listing?.shown(hidden: false) ?? []).filter {
            $0.kind != .file && (query.isEmpty || $0.name.localizedStandardContains(query))
        }
    }

    private struct Reading: Equatable {
        let connection: UUID?
        let again: Int
    }

    var body: some View {
        let known = projects
        List {
            if let listing, listing.rows != nil {
                ForEach(rows) { row in
                    let what = known[row.path]
                    Button {
                        way.append(.folder(computer, row.path, use))
                    } label: {
                        FolderRowLabel(
                            symbol: what == true ? "arrow.triangle.branch" : "folder",
                            name: ReviewSource.visible(row.name),
                            detail: what == nil
                                ? "" : what == true ? String(localized: "Git project") : String(localized: "Project"),
                            opens: true)
                    }
                    .modifier(FolderRowLook(id: "start-folder-" + row.name))
                }
                if rows.isEmpty, query.isEmpty {
                    ContentUnavailableView("No subfolders", systemImage: "folder")
                        .frame(maxWidth: .infinity).padding(.vertical, 40)
                        .listRowSeparator(.hidden).listRowBackground(Color.clear)
                }
            } else if let trouble = listing?.trouble {
                RetryNotice(error: words(trouble)) { again += 1 }
                    .listRowSeparator(.hidden).listRowBackground(Color.clear)
            } else {
                ProgressView().frame(maxWidth: .infinity).padding(.vertical, 40)
                    .listRowSeparator(.hidden).listRowBackground(Color.clear)
            }
        }
        .listStyle(.plain).scrollContentBackground(.hidden)
        // Over the list, not in a row of it: a row cuts what was typed to one line.
        .overlay {
            if listing?.rows != nil, rows.isEmpty, !query.isEmpty { ContentUnavailableView.search(text: query) }
        }
        .contentMargins(.top, 0, for: .scrollContent)
        .scrollDismissesKeyboard(.immediately)
        .clearTop()
        .navigationTitle(Text(verbatim: listing.map { title($0.path) } ?? "")).navigationBarTitleDisplayMode(.inline)
        .barSubtitle(host.map(fleet.computerName), sheet: true)
        .toolbarTitleMenu { above }
        .startSearch($query, prompt: Text("Filter folders"), id: "start-folder-filter", focused: $filtering)
        .pageFoot {
            if let listing, listing.rows != nil, allowed(listing.path) {
                MainAction("Choose Folder") { choose(listing) }.accessibilityIdentifier("start-folder-choose")
            }
        }
        .task(id: Reading(connection: host?.canInteract == true ? host?.connectionID : nil, again: again)) {
            guard let host else { return }
            if places == nil, host.projects.catalog?.begins == true {
                await fleet.startDraft.facts.readPlaces(of: host)
            }
            let listing = listing ?? FolderListing(asked ?? first)
            self.listing = listing
            await listing.read(on: host)
        }
    }

    /// Where it begins. What is opened or was moved is most often beside the
    /// other projects; what is no project is not.
    private var first: String {
        let home = places?.home ?? "."
        guard let places, places.usualThere else { return home }
        let now = StartNow(fleet)
        return switch use {
        case .loose: home
        case .parent:
            (now.kind == .new ? now.goals.new.parent : now.goals.clone?.parent) ?? places.usual
        case .open, .there, .moved, .chat: places.usual
        }
    }

    /// What of these folders is known already: a project of the list, or one
    /// in Git.
    private var projects: [String: Bool] {
        var all = [String: Bool]()
        for folder in places?.folders ?? [] where folder.git { all[folder.folder] = true }
        for project in host?.startProjects ?? [] where !project.archived { all[project.root] = project.git }
        return all
    }

    private func title(_ path: String) -> String {
        if path == "." || path == places?.home || places == nil && host?.abbreviate(path) == "~" {
            return FolderPath.homeName
        }
        return ReviewSource.visible(FolderPath.name(path))
    }

    private func words(_ trouble: FolderListing.Trouble) -> String {
        switch trouble {
        case .offline: String(localized: "\(host.map(fleet.computerName) ?? "") is not connected")
        case .tooMany: String(localized: "Too many files to list")
        case .gone: String(localized: "This folder is no longer there")
        case .closed(let why): why
        }
    }

    /// The folders over this one, the nearest first.
    @ViewBuilder private var above: some View {
        if let listing, listing.rows != nil {
            let chain = FolderPath.chain(listing.path, home: places?.home)
            Picker("Folder", selection: Binding(get: { listing.path }, set: { go(to: $0) })) {
                ForEach(chain, id: \.self) { path in
                    Label {
                        Text(verbatim: title(path))
                    } icon: {
                        Image(systemName: title(path) == FolderPath.homeName ? "house" : "folder")
                    }
                    .tag(path)
                }
            }
            .pickerStyle(.inline)
            if let home = places?.home, !chain.contains(home) {
                Divider()
                Button(FolderPath.homeName, systemImage: "house") { go(to: home) }
            }
        }
    }

    /// One gone through already is gone back to; else it stands in place of
    /// those that were opened.
    private func go(to path: String) {
        guard path != listing?.path else { return }
        if let at = way.lastIndex(where: { $0 == .folder(computer, path, use) }) {
            way.removeSubrange((at + 1)...)
        } else {
            let before = way.prefix { if case .folder = $0 { false } else { true } }
            way = Array(before) + [.folder(computer, path, use)]
        }
    }

    /// The whole disk is no folder to work in, and one's home is no project.
    private func allowed(_ path: String) -> Bool {
        // Work in no project goes on in one now: not where all other work without one is.
        if use == .open, fleet.turns != nil { return StartNow(fleet).becomes(path) }
        guard path != "/" else { return use == .parent }
        return ![.there, .moved].contains(use) || path != places?.home
    }

    private func choose(_ listing: FolderListing) {
        guard let host else { return }
        let draft = fleet.pageDraft
        let path = listing.path
        let git = listing.shown(hidden: true).contains { $0.name == ".git" }
        fleet.closeStart()
        switch use {
        case .open where fleet.isHome(path, on: host): draft.chooseLoose(on: host.id)
        case .open: fleet.stand(on: path, on: host, git: git)
        case .loose: draft.choose(loose: fleet.isHome(path, on: host) ? nil : path, on: host.id)
        case .parent: draft.put(in: path, leaf: draft.leaf)
        case .there: fleet.stand(on: path, on: host, about: draft.goals.clone.map(StartNow(fleet).about), git: git)
        case .moved:
            guard let source = StartNow(fleet).source else { return }
            Task { await fleet.relocate(source, to: path, on: host) }
        case .chat(let terminal, let note): host.terminals[terminal]?.chatFeed().goes(on: path, under: note)
        }
    }
}

/// Where a new folder goes, or that of a repository: its whole path to be
/// written, and the folders that are most often meant.
struct StartPathPage: View {
    @Binding var way: [StartStep]
    @Environment(Fleet.self) private var fleet
    @FocusState private var writing: Bool
    /// What was written is no path.
    @State private var wrong = 0

    private var draft: StartDraft { fleet.pageDraft }

    var body: some View {
        let now = StartNow(fleet)
        let clone = now.goals.clone
        let folder = clone.flatMap(now.cloneFolder) ?? now.newFolder.map { ($0.parent, $0.leaf ?? "") }
        let before = folder.map { now.short($0.parent) + "/" + $0.leaf } ?? ""
        let typed = fleet.forms[.place(before)] ?? before
        Form {
            Group {
                Section {
                    TextField(
                        "Folder", text: Binding(get: { typed }, set: { fleet.forms[.place(before)] = $0 }),
                        prompt: Text(verbatim: "~/Developer")
                    )
                    .literalInput().focused($writing).submitLabel(.done).onSubmit { use(typed, now) }
                    .lights(wrong) { String(localized: "A folder is named from / or from ~.") }
                    .accessibilityIdentifier("start-path")
                } footer: {
                    if wrong > 0, parts(typed, now) == nil {
                        Text("A folder is named from / or from ~.").foregroundStyle(Ink.failedText)
                    }
                }
                Section("Put it in") {
                    ForEach(offers(folder?.parent, now), id: \.self) { parent in
                        Button {
                            draft.put(in: parent, leaf: draft.leaf)
                            done()
                        } label: {
                            HStack {
                                Text(verbatim: ReviewSource.visible(now.short(parent))).lineLimit(1).truncationMode(
                                    .middle)
                                Spacer(minLength: Measure.gap)
                                if parent == folder?.parent {
                                    Image(systemName: "checkmark").font(.subheadline.weight(.bold))
                                        .foregroundStyle(Brand.blue)
                                }
                            }
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(parent == folder?.parent ? .isSelected : [])
                        .accessibilityIdentifier("start-path-in-" + now.short(parent))
                    }
                    further("Another Folder…", .parent, id: "start-path-other")
                }
                if clone != nil {
                    Section { further("It Is There Already…", .there, id: "start-path-there") }
                }
            }
            .listRowBackground(Rectangle().fill(Plane.field))
        }
        // On the ground of the list, which it may stand beside in one sheet.
        .scrollContentBackground(.hidden)
        .scrollDismissesKeyboard(.interactively)
        .navigationTitle("Folder").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(now.computer.map(fleet.computerName), sheet: true)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Done", systemImage: "checkmark") { use(typed, now) }.tint(Brand.blue)
                    .accessibilityIdentifier("start-path-done")
            }
        }
    }

    private func further(_ words: LocalizedStringKey, _ use: FolderUse, id: String) -> some View {
        Button {
            writing = false
            if let host = StartNow(fleet).computer { way.append(.folder(host.id, nil, use)) }
        } label: {
            WayRow(name: words) {}
        }
        .buttonStyle(.plain).accessibilityIdentifier(id)
    }

    /// The usual place, the one that is chosen, and those of the last ones.
    private func offers(_ chosen: String?, _ now: StartNow) -> [String] {
        var all = [String]()
        for one in [now.places?.usual, chosen].compactMap({ $0 }) + (now.places?.last ?? []) where !all.contains(one) {
            all.append(one)
        }
        return all
    }

    /// The folder it goes into, and its own name; without one the name of the
    /// project is spelled for it.
    private func parts(_ words: String, _ now: StartNow) -> (parent: String, leaf: String?)? {
        let words = words.trimmingCharacters(in: .whitespacesAndNewlines)
        guard words.contains("/") || words == "~", let whole = now.places?.whole(words) else { return nil }
        if words.hasSuffix("/") || words == "~" { return (whole, nil) }
        return (FolderPath.above(whole), FolderPath.name(whole))
    }

    private func use(_ words: String, _ now: StartNow) {
        guard let (parent, leaf) = parts(words, now) else {
            wrong += 1
            writing = true
            return
        }
        // As its name is spelled it stays the name's.
        let own = now.goals.clone.map(\.place.name) ?? FolderName.spelled(now.goals.new.name)
        draft.put(in: parent, leaf: leaf == own ? nil : leaf)
        done()
    }

    private func done() {
        fleet.forms.leavePlace()
        fleet.closeStart()
    }
}
