import SwiftUI

/// What is new in the Moonship on this phone, and the way to what the last
/// release says of itself.
struct NewsPage: View {
    /// Which version's page was read, in the app's own defaults.
    static let read = "release-notes-read"
    @AppStorage(NewsPage.read) private var readVersion = ""
    @Environment(\.dynamicTypeSize) private var type

    private var pad: Bool { UIDevice.current.userInterfaceIdiom == .pad }

    var body: some View {
        Form {
            Section {
                HStack(spacing: 14) {
                    if !type.isAccessibilitySize { MoonMark().frame(width: 46).accessibilityHidden(true) }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: ComputerStand.phone).font(.title2.weight(.bold)).monospacedDigit()
                        Text(pad ? "Installed on this iPad" : "Installed on this phone").font(.subheadline)
                            .foregroundStyle(Ink.secondary)
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("installed-release")
            }
            Section {
                Text("Every workspace of every computer is in one list; the one that waits for you says so.")
                Text("Changes name the next step: commit, push or pull request.")
                Text("A workspace starts from one field: write what the agent should do.")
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
                    .buttonStyle(.bordered).buttonBorderShape(.capsule)
                    .accessibilityIdentifier("release-notes-again")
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
