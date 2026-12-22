import MoonshipBridge
import SwiftUI

/// What stands in a chat's field: its words, and the files chosen to go with
/// them. They belong to the conversation and not to a view of it: read once,
/// and kept on this phone as they change, whoever changes them and whether or
/// not the chat is in sight. All that shows the conversation has the same ones.
@MainActor @Observable
final class ChatWriting {
    /// What the field says of words that came along from the conversation its
    /// Terminal showed before.
    static let moved =
        "This Terminal shows another conversation now: what you wrote for the one before stands here."

    /// The conversation; nil until its computer names one. The words wait
    /// here for it then, and are kept once it does.
    let chat: String?
    var text: String { didSet { if text != oldValue { keep() } } }
    /// Files chosen here, for as long as the app runs.
    var attached: [Attachment] = []

    /// Those read since the app started, by their conversations.
    static var read = [String: ChatWriting]()

    static func of(_ chat: String) -> ChatWriting {
        if let writing = read[chat] { return writing }
        let writing = ChatWriting(chat)
        read[chat] = writing
        return writing
    }

    init(_ chat: String? = nil) {
        self.chat = chat
        text = chat.flatMap { UserDefaults.standard.string(forKey: Self.name($0)) } ?? ""
    }

    /// What was written in more than one place, together in the field.
    static func joined(_ words: [String]) -> String {
        words.filter { ChatAsk.words($0) != nil }.joined(separator: "\n\n")
    }

    private static func name(_ chat: String) -> String { "chat-draft-" + chat }

    private func keep() {
        guard let chat else { return }
        #if DEBUG
            // A picture's words are not the chat's own: they would stay for the next one.
            if UserDefaults.standard.string(forKey: "MoonshipTestDraft") != nil { return }
        #endif
        if text.isEmpty {
            UserDefaults.standard.removeObject(forKey: Self.name(chat))
        } else {
            UserDefaults.standard.set(text, forKey: Self.name(chat))
        }
    }
}

extension ChatFeed {
    /// The conversation the Terminal shows now: the field is that one's. What
    /// was being written as another stood there, before a "/clear" in it, goes
    /// on after what this one's field holds. A waiting message being changed
    /// is not sent to this one: its words, and those that stood in the field
    /// before it, are words here.
    func goOn(with chat: String?) {
        guard let chat, chat != writing.chat else { return }
        let before = writing
        var words = [before.text]
        if before.chat != nil, let editing {
            words.append(editing.before)
            self.editing = nil
        }
        writing = .of(chat)
        attached += before.attached
        before.attached = []
        before.text = ""
        words.removeAll { ChatAsk.words($0) == nil || $0 == draft }
        guard !words.isEmpty else { return }
        draft = ChatWriting.joined([draft] + words)
        if before.chat != nil { fieldNote = ChatWriting.moved }
        typed()
    }

    /// Words from elsewhere, after what stands in the field: a message of
    /// their own. False where they would not be kept.
    func add(_ words: String) -> Bool {
        guard writing.chat != nil else { return false }
        draft = ChatWriting.joined([draft, words])
        typed()
        return true
    }
}

extension Terminal {
    /// Words can be written in its chat: in one of its own always, in a
    /// followed conversation where its computer types them there.
    var chatTakesWords: Bool {
        let feed = chatFeed()
        return chatID != nil || !feed.over && feed.state?.can.contains("queue") == true
    }
}
