import MoonshipBridge
import SwiftUI

// New work that starts while its page stays: empty, with the same place, agent and model, for the next one.

/// What became of the last one that was started so, said on the page for a moment.
struct StartStayed: Identifiable {
    let id = UUID()
    let name: String
    let start: Starting
    @MainActor var failed: Bool { start.failure != nil }
}

extension StartDraft {
    /// `start` went, and the page waits for nothing: what was chosen for it (`before`) is chosen still. Words that were
    /// put aside for something else come back as they always do.
    func stays(after start: Starting, chosen before: StartAsk) {
        guard sent === start else { return }
        start.stays = true
        sent = nil
        if empty { choose(as: before, place: start.order.begin == nil) }
        askKeyboard()
    }

    func say(_ start: Starting) {
        guard start.stays else { return }
        let name = start.called?.nilIfEmpty ?? start.name
        stayed = StartStayed(name: name.count > 60 ? name.prefix(60) + "…" : name, start: start)
    }
}

/// "Started: Mend the parser", with Open.
struct StartStayedLine: View {
    let stayed: StartStayed
    @Environment(Fleet.self) private var fleet

    var body: some View {
        NoticeLine(
            Text(
                stayed.failed ? "Not started: \(ReviewSource.visible(stayed.name))" : "Started: \(ReviewSource.visible(stayed.name))"),
            actionTitle: Text("Open"), actionID: "start-stayed-open"
        ) {
            fleet.startDraft.stayed = nil
            fleet.open(stayed.start)
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("start-stayed")
        .task(id: stayed.id) {
            try? await Task.sleep(for: stayed.failed ? NoticeLine.next : .seconds(5))
            if !Task.isCancelled, fleet.startDraft.stayed?.id == stayed.id { fleet.startDraft.stayed = nil }
        }
    }
}
