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
                Image(systemName: icon).foregroundStyle(theme.tint).frame(width: 22).accessibilityHidden(true)
            }
            Text(action)
        }
    }

    private func previous(_ version: String, _ change: LocalizedStringKey) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(verbatim: version).font(.headline.monospacedDigit()).accessibilityAddTraits(.isHeader)
            Text(change)
        }
        .fixedSize(horizontal: false, vertical: true)
        .padding(.vertical, 4)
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
                        "Tap **New workspace** under your projects. An unused name and the project you are in are already filled in, so you can start right away."
                    )
                    feature("square.3.layers.3d", "Every workspace has its own row and keeps the name you give it.")
                    feature(
                        "folder",
                        "To work on the same files in separate terminals, choose **This folder** under **Start from**.")
                    Text("For names and shared folders, update Moonship on the computer to 0.16.")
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
            Section("Earlier versions") {
                previous(
                    "0.15.8 (94)",
                    "Some terminals run pasted lines immediately. In those terminals, **Insert** and **Send** ask first. Cancel to keep your draft."
                )
                previous(
                    "0.15.6 (93)",
                    "Read the latest GitHub release notes here before updating. Installed notes still work offline."
                )
                VStack(alignment: .leading, spacing: 10) {
                    Text(verbatim: "0.15.5 (92)").font(.headline.monospacedDigit()).accessibilityAddTraits(.isHeader)
                    feature("square.stack.3d.up", "Tap a workspace in **Projects** to return to its last terminal.")
                    feature("checklist", "Link an issue to a workspace in **GitHub tasks**.")
                    feature("cpu", "Save instructions for recurring work in **Bots**.")
                    Text("For the new project tools, update Moonship on the computer you connect to.")
                        .font(.footnote).foregroundStyle(theme.muted)
                }
                .fixedSize(horizontal: false, vertical: true)
                .padding(.vertical, 4)
                previous(
                    "0.15.1 (91)",
                    "Tap + and choose New terminal. As the tab opens, your keys no longer go to the old terminal. Your agent reply stays a draft."
                )
                previous(
                    "0.15.0 (90)",
                    "Scroll up in a terminal and switch between several tabs. Return to the same line in your history."
                )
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
