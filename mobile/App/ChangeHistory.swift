import MoonshipBridge
import SwiftUI

struct ChangeHistory: View {
    let host: Computer
    let terminal: Terminal
    let folder: String
    let selected: ReviewRevision?
    let choose: (ReviewRevision?) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var catalog: ReviewHistory?
    @State private var failure: String?
    @State private var query = ""
    @State private var branches = false
    @State private var request = UUID()

    var body: some View {
        NavigationStack {
            Group {
                if let catalog {
                    let rows = (branches ? catalog.branches : catalog.commits).filter {
                        query.isEmpty || $0.name.localizedStandardContains(query)
                            || $0.short.localizedStandardContains(query)
                            || $0.detail.localizedStandardContains(query)
                    }
                    List {
                        if selected != nil {
                            Button("Working tree", systemImage: "arrow.uturn.backward") { set(nil) }
                        }
                        Section {
                            if rows.isEmpty && !query.isEmpty {
                                EmptySearch("No results", text: $query, id: "history")
                            } else if rows.isEmpty {
                                Text("No other branches to compare.").foregroundStyle(.secondary)
                            } else {
                                ForEach(rows) { revision in
                                    Button {
                                        set(revision)
                                    } label: {
                                        HStack {
                                            VStack(alignment: .leading, spacing: 5) {
                                                Text(verbatim: ReviewSource.visible(revision.name)).font(
                                                    .body.weight(.medium)
                                                )
                                                .lineLimit(3)
                                                HStack(spacing: 7) {
                                                    Text(verbatim: revision.short).font(.caption.monospaced())
                                                        .foregroundStyle(Color.accentColor)
                                                    Text(verbatim: ReviewSource.visible(revision.detail)).font(.caption)
                                                        .foregroundStyle(.secondary)
                                                }
                                            }
                                            Spacer()
                                            if selected == revision {
                                                Image(systemName: "checkmark").foregroundStyle(Color.accentColor)
                                            }
                                        }.frame(minHeight: 44).contentShape(.rect)
                                    }.buttonStyle(.plain)
                                }
                            }
                        } header: {
                            if branches {
                                Text("Compare from the common ancestor to your latest commit.")
                            } else {
                                Text("Recent commits")
                            }
                        }
                    }
                    .scrollDismissesKeyboard(.immediately)
                    .safeAreaInset(edge: .top, spacing: 0) {
                        Picker("History", selection: $branches) {
                            Text("Commits").tag(false)
                            Text("Branches").tag(true)
                        }.pickerStyle(.segmented).padding(.horizontal, 16).padding(.vertical, 6)
                            .background(.bar).onChange(of: branches) { query = "" }
                    }
                    .listFilter("Search history", text: $query, id: "history")
                } else if let failure {
                    RetryNotice(error: failure) { request = UUID() }
                } else {
                    ProgressView()
                }
            }
            .sheetTitle("History")
            .onAppear { branches = selected?.isBranch ?? false }
            .task(id: request) {
                failure = nil
                do {
                    guard let bridge = host.bridge, host.terminals[terminal.id] === terminal else {
                        throw BridgeFailure.disconnected
                    }
                    let result = try await bridge.history(terminal: terminal.id, in: folder)
                    guard host.bridge === bridge, host.terminals[terminal.id] === terminal else {
                        throw BridgeFailure.disconnected
                    }
                    if !Task.isCancelled { catalog = result }
                } catch { if !Task.isCancelled { failure = error.localizedDescription } }
            }
        }
    }

    private func set(_ revision: ReviewRevision?) {
        choose(revision)
        dismiss()
    }
}
