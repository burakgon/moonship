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
                    feature("square.stack.3d.up", "Tap a workspace in **Projects** to return to its last terminal.")
                    feature("checklist", "Link an issue to a workspace in **GitHub tasks**.")
                    feature("cpu", "Save instructions for recurring work in **Bots**.")
                }
                .fixedSize(horizontal: false, vertical: true)
                .padding(.vertical, 6)
            } header: {
                Text("Installed version")
            } footer: {
                Text("For the new project tools, update Moonship on the computer you connect to.")
                    .foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
            }
            Section {
                if let latest = URL(string: "https://github.com/burakgon/moonship/releases/latest") {
                    Link(destination: latest) {
                        Label("GitHub release notes", systemImage: "arrow.up.right.square")
                            .labelStyle(FormActionLabel())
                    }
                    .accessibilityIdentifier("github-release-notes")
                }
            } header: {
                Text("Before you update")
            } footer: {
                Text("This page works offline. Open GitHub for the desktop release and mobile source code.")
                    .foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
            }
            Section("Earlier versions") {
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
