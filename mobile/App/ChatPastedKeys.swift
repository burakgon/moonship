import MoonshipBridge
import SwiftUI

// A key that is pasted among the words of a message: a place with its name stands there, and the agent gets the key in
// a private file. The key itself is held by this app alone, for as long as it runs, and is written nowhere here.

enum ChatPastedKeys {
    static let most = 8
    private static let longest = 4096

    static func place(_ name: String) -> String { "⟦\(name)⟧" }

    /// The names of the places among some words, each once, in their order.
    static func names(in words: String) -> [String] {
        var found = [String]()
        for match in words.matches(of: /⟦([A-Za-z_][A-Za-z0-9_]{0,63})⟧/) where !found.contains(String(match.1)) {
            found.append(String(match.1))
        }
        return found
    }

    static func fits(_ name: String) -> Bool { name.wholeMatch(of: /[A-Za-z_][A-Za-z0-9_]{0,63}/) != nil }

    static func takes(_ value: String) -> Bool { !value.isEmpty && value.utf8.count <= longest && !value.contains(where: \.isNewline) }

    /// A name like this one that nothing in the field has yet.
    static func free(_ name: String, but taken: some Collection<String>) -> String {
        let name = fits(name) ? name : "KEY"
        guard taken.contains(name) else { return name }
        return (2...).lazy.map { "\(name)_\($0)" }.first { !taken.contains($0) } ?? name
    }

    /// What a message says for a person: each place by its name alone.
    static func shown(_ words: String, _ names: [String]) -> String {
        names.reduce(words) { $0.replacing(place($1), with: "🔑\u{00a0}" + $1) }
    }
}

extension ChatFeed {
    /// The keys whose places stand in the field, and whether this app holds each.
    var pastedKeys: [(name: String, tail: String?)] {
        guard state?.can.contains("secrets") == true else { return [] }
        return ChatPastedKeys.names(in: draft).map { name in (name, writing.keys[name].map { String($0.suffix(4)) }) }
    }

    /// A known key was pasted: its place goes into the words and not the key.
    func takesPastedKey(in words: String) -> Bool {
        guard state?.can.contains("secrets") == true, words.utf8.count > draft.utf8.count + 8 else { return false }
        let (text, _) = ChatPasted.inserted(in: words, over: draft)
        guard let key = KnownKeys.key(in: text), ChatPastedKeys.takes(key.value), let at = words.range(of: text) else { return false }
        // One that was brought back as it is stays so.
        guard !writing.plainKeys.contains(key.value) else { return false }
        let here = ChatPastedKeys.names(in: draft)
        guard here.count < ChatPastedKeys.most else { return false }
        // One that waits to be pasted again is that one, and the same key has the name it had.
        let name = here.first { $0 == key.name && writing.keys[$0] == nil }
            ?? writing.keys.first { $0.value == key.value && !here.contains($0.key) }?.key ?? ChatPastedKeys.free(key.name, but: here + writing.keys.keys)
        writing.keys[name] = key.value
        let before = String(words[..<at.lowerBound]), after = String(words[at.upperBound...])
        write(here.contains(name) ? before + after : before + ChatPastedKeys.place(name) + after)
        return true
    }

    func renameKey(_ name: String, to new: String) {
        let new = new.trimmingCharacters(in: .whitespaces)
        guard new != name, ChatPastedKeys.fits(new), writing.keys[new] == nil, let key = writing.keys.removeValue(forKey: name) else { return }
        writing.keys[new] = key
        write(draft.replacing(ChatPastedKeys.place(name), with: ChatPastedKeys.place(new)))
    }

    func removeKey(_ name: String) {
        writing.keys[name] = nil
        write(draft.replacing(ChatPastedKeys.place(name), with: ""))
    }

    /// The key itself stands among the words, as any other: the person said so.
    func plainKey(_ name: String) {
        guard let key = writing.keys.removeValue(forKey: name) else { return }
        writing.plainKeys.insert(key)
        write(draft.replacing(ChatPastedKeys.place(name), with: key))
    }

    /// What the draft says of them: never the key.
    var draftKeys: [String: Any] {
        let keys = pastedKeys.compactMap { key in key.tail.map { ["name": key.name, "tail": $0] } }
        return keys.isEmpty ? [:] : ["secrets": keys]
    }

    /// What goes with a message: those whose places it has and that are held here.
    func keys(for words: String) -> [[String: Any]] {
        ChatPastedKeys.names(in: words).compactMap { name in writing.keys[name].map { ["name": name, "value": $0] } }
    }
}

/// The keys of the field, over its words, each to be renamed, taken off or put there as it is.
struct ChatPastedKeysRow: View {
    let feed: ChatFeed
    @State private var renames: String?
    @State private var bares: String?
    @State private var new = ""

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(feed.pastedKeys, id: \.name) { key in
                    AttachedChip(symbol: "key", name: key.tail.map { "\(key.name) •••• \($0)" } ?? key.name, menu: AnyView(entries(key.name, held: key.tail != nil))) {
                        feed.removeKey(key.name)
                    }
                    .accessibilityIdentifier("chat-key-" + key.name)
                }
            }
            .padding(.horizontal, 8)
        }
        .modifier(ChipRoom())
        .padding(.top, 8)
        .alert("Rename the Key", isPresented: Binding(get: { renames != nil }, set: { if !$0 { renames = nil } }), presenting: renames) { name in
            TextField("NAME", text: $new).textInputAutocapitalization(.characters).autocorrectionDisabled()
            Button("Cancel", role: .cancel) {}
            Button("Rename") { feed.renameKey(name, to: new) }
        }
        .alert("Paste the key as it is?", isPresented: Binding(get: { bares != nil }, set: { if !$0 { bares = nil } }), presenting: bares) { name in
            Button("Cancel", role: .cancel) {}
            Button("Paste as Is", role: .destructive) { feed.plainKey(name) }
        } message: { _ in
            Text("The full key will appear in your draft and chat history if you send it.")
        }
        if feed.pastedKeys.contains(where: { $0.tail == nil }) {
            Text("This key was pasted on another device or before the app started anew. Paste it again to send it.")
                .font(.footnote).foregroundStyle(Ink.waitingText).padding(.horizontal, 12).padding(.top, 4)
                .frame(maxWidth: .infinity, alignment: .leading).accessibilityIdentifier("chat-key-again")
        }
    }

    @ViewBuilder private func entries(_ name: String, held: Bool) -> some View {
        if held {
            Button("Rename…", systemImage: "pencil") { (new, renames) = (name, name) }
            Button("Paste as Is…", systemImage: "text.cursor") { bares = name }
        }
        Button("Remove", systemImage: "trash", role: .destructive) { feed.removeKey(name) }
    }
}
