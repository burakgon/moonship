import SwiftUI

struct ReleaseNotesLink: View {
    @AppStorage("release-notes-read") private var readVersion = ""

    var body: some View {
        let version = Diagnostics.version
        let unread = readVersion != version
        NavigationLink {
            ReleaseNotes().onAppear { readVersion = version }
        } label: {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 8) {
                    Text("What’s New")
                    if unread {
                        Circle().fill(.tint).frame(width: 8, height: 8).accessibilityHidden(true)
                    }
                }
                Text(verbatim: version).font(.subheadline.monospacedDigit()).foregroundStyle(.secondary)
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(minHeight: 44)
        }
        .accessibilityIdentifier("settings-whats-new")
        .accessibilityLabel("What’s New")
        .accessibilityValue(unread ? Text("Unread · \(version)") : Text(verbatim: version))
    }
}

private struct ReleaseNotes: View {
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.theme) private var theme

    private func feature(_ icon: String, _ action: LocalizedStringKey) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            if !type.isAccessibilitySize {
                Image(systemName: icon).foregroundStyle(.primary).frame(width: 22).accessibilityHidden(true)
            }
            Text(action)
        }
    }

    var body: some View {
        List {
            Section {
                VStack(alignment: .leading, spacing: 14) {
                    HStack(spacing: 10) {
                        if type < .xxLarge { MoonMark().frame(width: 42).accessibilityHidden(true) }
                        Text(verbatim: Diagnostics.version)
                            .font(.title2.bold().monospacedDigit())
                            .accessibilityAddTraits(.isHeader)
                            .accessibilityIdentifier("installed-release")
                    }
                    Text(
                        "Every workspace of every computer is on one list, and the one that waits for you says so. Tap it to answer."
                    )
                    feature(
                        "arrow.triangle.branch",
                        "**Changes** names the next step: commit, push or open the pull request.")
                    feature("plus", "Start a workspace from one field: say what the agent should do.")
                    Text("Changes and tasks need an updated Moonship on the computer.")
                        .font(.footnote).foregroundStyle(theme.muted)
                }
                .fixedSize(horizontal: false, vertical: true)
                .padding(.vertical, 6)
            } header: {
                Text("Installed version")
            }
            Section {
                NavigationLink {
                    PublishedRelease()
                } label: {
                    Label("Preview release notes", systemImage: "doc.text.magnifyingglass")
                        .labelStyle(FormActionLabel())
                }
                .accessibilityIdentifier("preview-release-notes")
                GitHubReleaseLink()
            } header: {
                Text("Before you update")
            } footer: {
                Text(
                    "Opening the preview fetches notes from GitHub. The release includes desktop packages and mobile source code."
                )
                .foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
        .listSectionSpacing(.compact)
        .navigationTitle("What’s New")
        .navigationBarTitleDisplayMode(.inline)
    }
}

private struct GitHubReleaseLink: View {
    var body: some View {
        if let latest = URL(string: "https://github.com/burakgon/moonship/releases/latest") {
            Link(destination: latest) {
                Label("Open on GitHub", systemImage: "arrow.up.right.square")
                    .labelStyle(FormActionLabel())
            }
            .accessibilityIdentifier("github-release-notes")
        }
    }
}

private struct PublishedRelease: View {
    private enum Status {
        case loading
        case ready(ReleasePreview)
        case failed
    }

    @State private var status: Status = .loading
    @State private var attempt = 0

    var body: some View {
        Group {
            switch status {
            case .loading:
                ProgressView("Loading release notes…")
            case .failed:
                ContentUnavailableView {
                    Label("Couldn’t load release notes", systemImage: "doc.text.magnifyingglass")
                } description: {
                    Text("Check your connection or open the release on GitHub.")
                } actions: {
                    Button("Try again") {
                        status = .loading
                        attempt += 1
                    }
                    .buttonStyle(.borderedProminent)
                    GitHubReleaseLink()
                }
            case .ready(let notes):
                content(notes)
            }
        }
        .navigationTitle("GitHub release notes")
        .navigationBarTitleDisplayMode(.inline)
        .task(id: attempt) {
            guard case .loading = status else { return }
            do {
                let notes = try await ReleasePreview.fetch()
                if !Task.isCancelled { status = .ready(notes) }
            } catch {
                if !Task.isCancelled { status = .failed }
            }
        }
    }

    private func content(_ notes: ReleasePreview) -> some View {
        List {
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    Text(verbatim: "GitHub · " + notes.version)
                        .font(.title2.bold().monospacedDigit())
                        .accessibilityAddTraits(.isHeader)
                        .accessibilityIdentifier("published-release")
                    Text(verbatim: notes.date).font(.subheadline.monospacedDigit()).foregroundStyle(.secondary)
                    Text("On this device · \(Diagnostics.version)")
                        .font(.subheadline.monospacedDigit())
                        .accessibilityIdentifier("preview-installed-version")
                    Text("Mac and Linux packages and mobile source code.").font(.subheadline)
                }
                .fixedSize(horizontal: false, vertical: true)
                .padding(.vertical, 4)
            }
            Section {
                ForEach(notes.entries.indices, id: \.self) { index in
                    switch notes.entries[index] {
                    case .heading(let title):
                        Text(verbatim: title).font(.headline).accessibilityAddTraits(.isHeader)
                    case .change(let text):
                        Text(verbatim: text).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            GitHubReleaseLink()
        }
        .listSectionSpacing(.compact)
    }
}
