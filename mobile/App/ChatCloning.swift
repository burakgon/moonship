import MoonshipBridge
import SwiftUI

/// What stands over a conversation while its repository is on its way (0.50): which it is,
/// where it goes, how far that is, and Stop. What is written meanwhile waits for it.
struct ChatCloning: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let clone: ChatClone
    @Environment(Fleet.self) private var fleet
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    /// The clone as its computer lists it.
    private var id: String? {
        host.projects.catalog?.coming.first { $0.terminal == terminal.id }?.id.word
            ?? fleet.startDraft.facts.clone(at: terminal.id, on: host.id)
    }
    private var stopping: Bool { clone.stopping || id.map(fleet.startDraft.facts.stopping.contains) == true }

    var body: some View {
        ChatCloneLine(host: host, place: clone.repository, folder: clone.folder, there: false) {
            // Beside each other where they fit, and in the largest type under each other.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 12) {
                    how
                    Spacer(minLength: 0)
                    stop
                }
                VStack(alignment: .leading, spacing: Measure.gap) {
                    how
                    stop
                }
            }
        }
        .frame(maxWidth: measure)
        .padding(.horizontal, Measure.edge).padding(.top, 10).padding(.bottom, 6)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-cloning")
    }

    @ViewBuilder private var how: some View {
        if stopping {
            words("Stopping…")
        } else if let server = clone.waits {
            words("Waiting for \(ReviewSource.visible(server))…")
        } else {
            HStack(spacing: 12) {
                ProgressView(value: Double(clone.percent ?? 0), total: 100).tint(Brand.blue)
                    .frame(minWidth: 120, maxWidth: 196)
                Text(Double(clone.percent ?? 0) / 100, format: .percent.precision(.fractionLength(0)))
                    .chatFont(size: ChatType.line).monospacedDigit().foregroundStyle(Ink.secondary).fixedSize()
            }
            .frame(minHeight: 32)
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("chat-cloning-percent")
        }
    }

    private func words(_ key: LocalizedStringKey) -> some View {
        Text(key).chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
            .fixedSize(horizontal: false, vertical: true).frame(minHeight: 32)
            .accessibilityIdentifier("chat-cloning-says")
    }

    @ViewBuilder private var stop: some View {
        if !stopping {
            Button("Stop") { end() }
                .buttonStyle(PlainAnswer()).chatFont(size: ChatType.line, weight: .semibold).fixedSize()
                .disabled(!host.canInteract)
                .accessibilityIdentifier("chat-cloning-stop")
        }
    }

    /// Its page comes back then, with everything that was written for it.
    private func end() {
        Tick.light()
        guard let id else {
            _ = feed.ask(["do": "stop"])
            return
        }
        Task { if let why = await fleet.stopClone(id, on: host) { feed.problemWithSend = why } }
    }
}

/// The repository, and under it the computer and the folder it goes to: over the chat until
/// it is there, and as the first line of what was said once it is.
struct ChatCloneLine<Below: View>: View {
    let host: Computer
    let place: RepositoryPlace?
    let folder: String
    let there: Bool
    @ViewBuilder let below: Below
    @Environment(Fleet.self) private var fleet
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    var body: some View {
        let name = ReviewSource.visible(place?.shown ?? FolderPath.name(folder))
        HStack(alignment: .firstTextBaseline, spacing: ChatType.gap) {
            Image(systemName: "arrow.down.to.line").chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
                .frame(width: mark).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(there ? "Cloned \(name)" : "Cloning \(name)").foregroundStyle(Ink.secondary)
                    Text(
                        verbatim: fleet.computerName(host) + " · " + ReviewSource.visible(fleet.short(folder, on: host))
                    )
                    .foregroundStyle(Ink.tertiary)
                }
                .chatFont(size: ChatType.line).lineLimit(2).truncationMode(.middle)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityElement(children: .combine)
                below
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

extension Fleet {
    /// A folder of a computer as a person writes it, from the home folder on.
    func short(_ path: String, on host: Computer) -> String {
        startDraft.facts.places[host.id]?.short(path) ?? host.abbreviate(path)
    }
}
