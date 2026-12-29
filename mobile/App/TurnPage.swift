import MoonshipBridge
import SwiftUI

/// One turn of a chat, to look at what it changed: by the files that its
/// checkpoints kept as it began and as it ended, in each repository of the
/// project where it changed any.
struct TurnShown: Hashable {
    struct Part: Hashable {
        /// Which of the workspace's repositories it is in, where it has several.
        let repository: Data?
        let version: ReviewRevision
    }

    /// Which turn of the chat it is, from one.
    let number: Int
    /// How many files it changed, and where.
    let files: String
    let parts: [Part]
}

extension ChatFeed {
    /// What `turn` changed as a page of its own shows it. `repositories`: those
    /// of its project now. Nothing where one of them did not keep both ends, or
    /// is no more of the project: then it could not be shown whole.
    func shown(_ turn: ChatItem, in repositories: [ProjectRepository]) -> TurnShown? {
        let all = turn.parts
        // One that names no repository is of the folder the chat works in.
        let changed = all.allSatisfy(\.name.isEmpty) ? Array(all.prefix(1)) : all.filter { ($0.files ?? 0) > 0 }
        var parts = [TurnShown.Part]()
        for part in changed {
            let one = repositories.first { $0.id.word == part.id } ?? repositories.first { $0.folder == part.folder }
            guard let version = version(part, of: turn), part.name.isEmpty || one != nil else { return nil }
            parts.append(.init(repository: part.name.isEmpty ? nil : one?.id.key, version: version))
        }
        guard !parts.isEmpty else { return nil }
        return TurnShown(number: number(of: turn), files: RepositoryWords.files(turn.changed), parts: parts)
    }

    /// Which turn of the chat it is, from one.
    private func number(of turn: ChatItem) -> Int { max(items.count { $0.kind == "turn" && $0.at <= turn.at }, 1) }

    /// What a turn changed in one of its repositories: from the files that were kept there as it began to those as
    /// it ended.
    func version(_ part: ChatTurnPart, of turn: ChatItem) -> ReviewRevision? {
        guard let began = part.began, let ended = part.ended else { return nil }
        // As a note on its lines tells an agent of it.
        return ReviewRevision(began: began, ended: ended, name: "turn \(number(of: turn)) of the chat")
    }
}

/// What one turn of a chat changed: its files, each a way to its changes, of
/// several repositories under the name of each.
struct TurnPage: View {
    let host: Computer
    let terminal: Terminal
    let turn: TurnShown
    @State private var read = [TurnShown.Part: Repository]()
    @State private var failures = [TurnShown.Part: String]()
    @State private var reading = 0

    private var several: Bool { turn.parts.count > 1 }

    var body: some View {
        List {
            if several, !read.isEmpty {
                ForEach(turn.parts, id: \.self) { part in
                    Section {
                        TitleRow(Text(verbatim: name(of: part)), first: part == turn.parts.first)
                        files(of: part)
                    }
                }
            } else if let part = turn.parts.first, let repo = read[part] {
                VersionFiles(
                    changes: repo.changes, version: part.version, host: host, terminal: terminal,
                    repository: part.repository)
            }
        }
        .listStyle(.plain)
        .overlay {
            if read.isEmpty {
                if let failure = turn.parts.lazy.compactMap({ failures[$0] }).first {
                    RetryNotice(error: failure) { reading += 1 }
                } else {
                    ProgressView()
                }
            } else if !several, read.values.allSatisfy(\.changes.isEmpty) {
                ContentUnavailableView("This turn changed no file", systemImage: "doc")
            }
        }
        .navigationTitle(Text("Turn \(turn.number) of this chat")).navigationBarTitleDisplayMode(.inline)
        .barSubtitle(turn.files)
        .task(id: reading) {
            for part in turn.parts where read[part] == nil {
                failures[part] = nil
                do {
                    let book = host.projects.changes(of: terminal, on: host, in: part.repository)
                    book.reads(for: terminal)
                    read[part] = try await book.list(of: part.version)
                } catch {
                    if Task.isCancelled { return }
                    failures[part] = error.localizedDescription
                }
            }
        }
        // Reached anew after it could not be read: it is read by itself.
        .onChange(of: host.canInteract) { _, can in if can, !failures.isEmpty { reading += 1 } }
    }

    private func name(of part: TurnShown.Part) -> String {
        let one = host.repositories(of: terminal).first { $0.id.key == part.repository }
        return one.map { ReviewSource.visible($0.name) } ?? ""
    }

    @ViewBuilder private func files(of part: TurnShown.Part) -> some View {
        if let repo = read[part] {
            if repo.changes.isEmpty {
                Text("This turn changed no file").font(.subheadline).foregroundStyle(Ink.secondary)
                    .listRowInsets(ChangesRow.insets)
            }
            VersionFiles(
                changes: repo.changes, version: part.version, host: host, terminal: terminal,
                repository: part.repository, within: name(of: part) + ":")
        } else if let failure = failures[part] {
            HStack(spacing: 12) {
                Text(verbatim: ChatWords.sentences(failure)).foregroundStyle(Ink.failedText)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Button("Try Again") { reading += 1 }
                    .buttonStyle(.plain).fontWeight(.semibold).foregroundStyle(Brand.blue)
                    .frame(minHeight: Measure.target)
            }
            .font(.subheadline).listRowInsets(ChangesRow.insets)
        } else {
            ProgressView().frame(maxWidth: .infinity, minHeight: Measure.target).listRowInsets(ChangesRow.insets)
        }
    }
}

/// The files that a commit or a turn changed, each a way to its changes there.
struct VersionFiles: View {
    let changes: [Change]
    let version: ReviewRevision
    let host: Computer
    let terminal: Terminal
    let repository: Data?
    /// The name of their repository, where there are several here.
    var within = ""

    var body: some View {
        ForEach(changes) { change in
            let file = ChangedFile([change], lines: nil)
            NavigationLink(value: WorkRoute(.diff(file.path, of: version), terminal, on: host, in: repository)) {
                FileRow(file: file)
            }
            .navigationLinkIndicatorVisibility(.hidden)
            .listRowInsets(EdgeInsets(top: 0, leading: Measure.margin, bottom: 0, trailing: Measure.margin))
            .accessibilityIdentifier("commit-file-" + within + file.path)
        }
    }
}
