import MoonshipBridge
import SwiftUI

/// A message that was sent while files of it were still read: it goes by itself once all of them are there. What is
/// written, added or taken away meanwhile calls that off, and it stands in the field as any other.
struct ChatHeldSend: Equatable {
    let chat: String
    let after: Bool
    let words: String
    let extras: ChatDraftExtras
    /// Those that were read, and how many more were on their way.
    let here: [UUID]
    let coming: Int
}

extension ChatFeed {
    /// The one that waits, as long as the field is as it was sent.
    var heldNow: ChatHeldSend? {
        guard let held = heldSend, held.chat == writing.chat, held.words == draft, held.extras == extras, editing == nil,
            attached.count + reading == held.here.count + held.coming, held.here == attached.prefix(held.here.count).map(\.id)
        else { return nil }
        return held
    }

    func hold(after: Bool, chat: String) {
        heldSend = ChatHeldSend(chat: chat, after: after, words: draft, extras: extras, here: attached.map(\.id), coming: reading)
        Tick.light()
    }

    /// A file was read, or will not be: where that was the last and all are here, the message goes.
    func heldGoes() {
        guard reading == 0, heldSend != nil else { return }
        let now = heldNow
        heldSend = nil
        if let now { sendField(after: now.after, chat: now.chat) }
    }
}

/// "Goes by itself once its 2 files are there.", with the way to call it off.
struct ChatHeldLine: View {
    let feed: ChatFeed

    var body: some View {
        let more = feed.reading
        ChatFieldLine(
            symbol: "clock",
            words: more == 1
                ? String(localized: "Goes by itself once its file is there.")
                : String(localized: "Goes by itself once its \(more) files are there."),
            id: "chat-held", press: "Don’t Send", pressID: "chat-held-off"
        ) {
            feed.heldSend = nil
        }
    }
}
