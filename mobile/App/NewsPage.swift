import SwiftUI

/// What is new in the Moonship on this phone, and the way to what the last
/// release says of itself.
struct NewsPage: View {
    /// Which version's page was read, in the app's own defaults.
    static let read = "release-notes-read"
    @AppStorage(NewsPage.read) private var readVersion = ""
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        Form {
            Section {
                HStack(spacing: 14) {
                    if !type.isAccessibilitySize { MoonMark().frame(width: 46).accessibilityHidden(true) }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: ComputerStand.phone).font(.title2.weight(.bold)).monospacedDigit()
                        Text("Installed on this phone").font(.subheadline).foregroundStyle(Ink.secondary)
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("installed-release")
            }
            Section {
                NewRow(
                    sign: "laptopcomputer.and.iphone", name: "All your computers on your phone",
                    detail:
                        "Connect it with one and press Add All: the others that this one is connected with are here too, without a password. A map shows them all."
                )
                NewRow(
                    sign: "folder.badge.plus", name: "Several repositories in one project",
                    detail:
                        "Put a website and its server into one project on the computer: one agent, one new branch and one Changes page for both."
                )
                NewRow(
                    sign: "moon.zzz", name: "An agent can sleep",
                    detail:
                        "Put to Sleep in a row’s menu ends its program and frees its memory. Its conversation stays, and your next message wakes it."
                )
                NewRow(
                    sign: "puzzlepiece.extension", name: "One list of MCP servers",
                    detail:
                        "Write a server down once on the computer, and every agent has it. A chat’s page About shows them and their tools."
                )
                NewRow(
                    sign: "clock", name: "It goes on at the reset",
                    detail:
                        "The chat of a Codex in a Terminal now says, too, when it goes on after its plan’s reset. Don’t Go On takes that back."
                )
                NewRow(
                    sign: "checkmark.circle", name: "Did the tests really pass?",
                    detail:
                        "Under an answer stands what ran and how it ended, whatever the agent says of it. Tap it to read what each run printed."
                )
                NewRow(
                    sign: "terminal", name: "Text stays under your finger",
                    detail:
                        "A Terminal scrolls like every other list, also over a slow connection, and stays where you leave it."
                )
                NewRow(
                    sign: "list.bullet", name: "One list, your last work on top",
                    detail:
                        "A project stands where you last wrote in it, whichever computer it is on. After twelve hours it is shut; press its name to go on where you left off."
                )
            } footer: {
                Text(
                    "Add All needs Moonship 0.43 on the computer your phone is connected with; the order of the list needs 0.50 there, several repositories 0.42, sleep and MCP servers 0.40, and what ran 0.39."
                )
            }
            Section {
                NavigationLink("Release Notes", value: MoreRoute.notes)
                    .accessibilityIdentifier("preview-release-notes")
                GitHubLink()
            }
        }
        .accessibilityIdentifier("news-page")
        .navigationTitle("What’s New").navigationBarTitleDisplayMode(.inline)
        .onAppear { readVersion = Diagnostics.version }
    }
}

/// One thing that is new: what it is, and under it what one does or sees.
private struct NewRow: View {
    let sign: String
    let name: LocalizedStringKey
    let detail: LocalizedStringKey
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        HStack(spacing: 14) {
            if !type.isAccessibilitySize {
                Image(systemName: sign).foregroundStyle(Ink.secondary).frame(width: 26).accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(name)
                Text(detail).font(.subheadline).foregroundStyle(Ink.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// The last release where it was published.
private struct GitHubLink: View {
    var body: some View {
        if let latest = URL(string: "https://github.com/burakgon/moonship/releases/latest") {
            Link(destination: latest) {
                WayRow(name: "Open on GitHub", sign: "arrow.up.right") {}.foregroundStyle(Color.primary)
            }
            .accessibilityIdentifier("github-release-notes")
        }
    }
}

/// What the last release says of itself, read from GitHub when this opens.
struct ReleaseNotesPage: View {
    private enum Status {
        case loading
        case ready(ReleasePreview)
        case failed
    }

    /// The changes under one of the notes' own headings.
    private struct Part: Identifiable {
        let id: Int
        var heading: String?
        var changes = [String]()
    }

    @State private var status: Status = .loading
    @State private var attempt = 0

    var body: some View {
        Form {
            if case .ready(let notes) = status { content(notes) }
        }
        .accessibilityIdentifier("release-notes-page")
        .overlay {
            switch status {
            case .loading:
                CardsGround()
                ProgressView()
            case .failed:
                CardsGround()
                ContentUnavailableView {
                    Label("The release notes did not come", systemImage: "wifi.slash")
                } description: {
                    Text("They are read from GitHub.").foregroundStyle(Ink.secondary)
                } actions: {
                    Button("Try Again") {
                        status = .loading
                        attempt += 1
                    }
                    .quietWay().accessibilityIdentifier("release-notes-again")
                }
            case .ready: EmptyView()
            }
        }
        .navigationTitle("Release Notes").navigationBarTitleDisplayMode(.inline)
        .task(id: attempt) {
            guard case .loading = status else { return }
            do {
                let notes = try await ReleasePreview.latest()
                if !Task.isCancelled { status = .ready(notes) }
            } catch {
                if !Task.isCancelled { status = .failed }
            }
        }
    }

    @ViewBuilder private func content(_ notes: ReleasePreview) -> some View {
        Section {
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: notes.version).font(.title2.weight(.bold)).monospacedDigit()
                    .accessibilityAddTraits(.isHeader).accessibilityIdentifier("published-release")
                Text(verbatim: notes.day()).font(.subheadline).foregroundStyle(Ink.secondary)
            }
            LabeledContent("On This Device") { Text(verbatim: ComputerStand.phone).monospacedDigit() }
                .accessibilityIdentifier("preview-installed-version")
        }
        ForEach(Self.parts(notes)) { part in
            Section {
                ForEach(part.changes.indices, id: \.self) { index in
                    Text(verbatim: part.changes[index]).textSelection(.enabled)
                }
            } header: {
                if let heading = part.heading { CardTitle(Text(verbatim: heading)) }
            }
        }
    }

    private static func parts(_ notes: ReleasePreview) -> [Part] {
        var parts = [Part]()
        for entry in notes.entries {
            switch entry {
            case .heading(let heading): parts.append(Part(id: parts.count, heading: heading))
            case .change(let change):
                if parts.isEmpty { parts.append(Part(id: 0)) }
                parts[parts.count - 1].changes.append(change)
            }
        }
        return parts.filter { !$0.changes.isEmpty }
    }
}
