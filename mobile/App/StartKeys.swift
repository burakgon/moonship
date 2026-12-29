import MoonshipBridge
import SwiftUI

// A key that is pasted into the first message of new work (0.54): its place stands in the words, as in a chat, and the
// computer is given the key itself just before the start, for that start alone.

/// Whose field has the places of keys that this app holds.
@MainActor protocol HoldsPastedKeys: AnyObject {
    /// The keys whose places stand in the words, and the end of each that is held.
    var pastedKeys: [(name: String, tail: String?)] { get }
    func renameKey(_ name: String, to new: String)
    func removeKey(_ name: String)
    func plainKey(_ name: String)
}

extension ChatPastedKeys {
    /// `words` with a place where a known key came among them at once, and that key; none where there is none, or
    /// where it was brought back as it is.
    static func placed(_ words: String, over draft: String, held: [String: String], plain: Set<String>)
        -> (words: String, name: String, value: String)?
    {
        guard words.utf8.count > draft.utf8.count + 8 else { return nil }
        let (text, _) = ChatPasted.inserted(in: words, over: draft)
        guard let key = KnownKeys.key(in: text), takes(key.value), let at = words.range(of: text), !plain.contains(key.value) else { return nil }
        let here = names(in: draft)
        guard here.count < most else { return nil }
        // One that waits to be pasted again is that one, and the same key has the name it had.
        let name = here.first { $0 == key.name && held[$0] == nil }
            ?? held.first { $0.value == key.value && !here.contains($0.key) }?.key ?? free(key.name, but: here + held.keys)
        let before = String(words[..<at.lowerBound]), after = String(words[at.upperBound...])
        return (here.contains(name) ? before + after : before + place(name) + after, name, key.value)
    }

    /// The words as a start hands them over: each place names the start's keys, too.
    static func handed(_ words: String, _ names: some Collection<String>, token: String) -> String {
        names.reduce(words) { $0.replacing(place($1), with: "⟦\($1):\(token)⟧") }
    }
}

/// The keys of a start, and the name its computer knows them by.
struct StartKeys: Equatable {
    let token: String
    let all: [String: String]

    init?(_ words: String, held: [String: String], token: String = BeginOrder.key()) {
        let names = ChatPastedKeys.names(in: words).filter { held[$0] != nil }
        guard !names.isEmpty else { return nil }
        self.token = token
        all = held.filter { names.contains($0.key) }
    }

    /// What its computer is asked before the start.
    var asks: [String] {
        get throws {
            let keys = all.sorted { $0.key < $1.key }.map { ["name": $0.key, "value": $0.value] }
            let data = try JSONSerialization.data(withJSONObject: ["secrets": keys], options: [.sortedKeys, .withoutEscapingSlashes])
            return ["start-keys", token, String(decoding: data, as: UTF8.self)]
        }
    }

    func handed(_ words: String) -> String { ChatPastedKeys.handed(words, all.keys, token: token) }
}

extension StartDraft: HoldsPastedKeys {
    var pastedKeys: [(name: String, tail: String?)] {
        ChatPastedKeys.names(in: words).map { name in (name, keys[name].map { String($0.suffix(4)) }) }
    }

    /// A known key was pasted: its place goes into the words and not the key.
    func takesPastedKey(in words: String, for id: UUID) -> Bool {
        guard sent == nil, id == self.id,
            let placed = ChatPastedKeys.placed(words, over: self.words, held: keys, plain: plainKeys)
        else { return false }
        keys[placed.name] = placed.value
        write(placed.words, for: id)
        return true
    }

    /// It started: its keys are with its computer, and here only as far as the field names them still.
    func forgetKeys(of start: Starting) {
        let here = ChatPastedKeys.names(in: words)
        for name in start.keys?.all.keys.map(\.self) ?? [] where !here.contains(name) { keys[name] = nil }
    }

    func renameKey(_ name: String, to new: String) {
        let new = new.trimmingCharacters(in: .whitespaces)
        guard new != name, ChatPastedKeys.fits(new), keys[new] == nil, let key = keys.removeValue(forKey: name) else { return }
        keys[new] = key
        words = words.replacing(ChatPastedKeys.place(name), with: ChatPastedKeys.place(new))
    }

    func removeKey(_ name: String) {
        keys[name] = nil
        words = words.replacing(ChatPastedKeys.place(name), with: "")
    }

    /// The key itself stands among the words, as any other: the person said so.
    func plainKey(_ name: String) {
        guard let key = keys.removeValue(forKey: name) else { return }
        plainKeys.insert(key)
        words = words.replacing(ChatPastedKeys.place(name), with: key)
    }
}

extension StartNow {
    /// Its computer takes a key beside the first message.
    var takesKeys: Bool { computer?.projects.catalog?.startKeys == true && asks }

    /// Why a start with the place of a key in its words cannot go as it is.
    var staysForKeys: String? {
        guard asks, let computer else { return nil }
        let keys = draft.pastedKeys
        guard let one = keys.first(where: { $0.tail == nil }) ?? keys.first else { return nil }
        if computer.projects.catalog?.startKeys != true, draft.keys[one.name] != nil {
            return String(localized: "Update Moonship on \(fleet.computerName(computer)) to start with a key, or take \(one.name) out.")
        }
        return one.tail == nil && computer.projects.catalog?.startKeys == true
            ? String(localized: "Paste \(one.name) again, or take it out.") : nil
    }
}

extension Fleet {
    /// Hands the keys of a start to its computer, before the start itself. Once more after a line that was lost does
    /// nothing twice.
    func handKeys(of start: Starting, to host: Computer) async throws {
        guard let keys = start.keys else { return }
        struct Kept {}
        _ = try await ask(try keys.asks, of: host) { _ in Kept() }
    }
}
