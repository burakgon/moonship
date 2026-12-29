import MoonshipBridge
import SwiftUI

/// Messages on their way: kept on this phone, whole and with their keys,
/// until the chat has taken them, and sent once.
enum ChatOutbox {
    struct Entry: Codable, Identifiable, Equatable {
        let key: String
        let text: String
        /// Files that the chat has under an id: a version before sent them
        /// up before their message waited here.
        var files = [String]()
        let when: String
        /// A window's quotes and files, which stood with the words.
        var extras: ChatDraftExtras?
        /// The names of the files chosen here; what is in them is kept beside.
        var chosen: [String]?
        /// Of a waiting message that was changed: where it goes in the queue.
        var place: Int?
        /// The one it was, while the chat has not said that it left the queue.
        var instead: String?
        /// Or the one that is changed where it waits, and its words before that.
        var edits: String?
        var was: String?
        /// Words after "/plan": the mode in which they are planned first.
        var plan: String?
        /// Words after "/compact": what it keeps.
        var compacts: Bool?
        /// It was taken out of a queue that was held, and goes back as it was: it lets
        /// nothing go (0.48).
        var hold: Bool?
        /// The message that was not sent, in whose place it goes (0.48).
        var replaces: String?
        /// The folder that its screen showed: where the conversation works in another by
        /// the time it comes, it is not sent there by itself (0.50).
        var folder: String?
        /// The computer its chat is on.
        var home: UUID?
        var id: String { key }

        /// The words as they were typed.
        var typed: String { (plan != nil ? "/plan " : compacts == true ? "/compact " : "") + text }

        /// How many files go with the words.
        var count: Int { files.count + (extras?.files.count ?? 0) + (chosen?.count ?? 0) }
    }

    static let kept = "chat-outbox-"
    private static func name(_ chat: String) -> String { kept + chat }

    static func entries(_ chat: String) -> [Entry] {
        guard let data = UserDefaults.standard.data(forKey: name(chat)) else { return [] }
        return (try? JSONDecoder().decode([Entry].self, from: data)) ?? []
    }

    @MainActor static func save(_ entries: [Entry], _ chat: String) {
        if entries.isEmpty { chats.remove(chat) } else { chats.insert(chat) }
        UserDefaults.standard.set(entries.isEmpty ? nil : try? JSONEncoder().encode(entries), forKey: name(chat))
    }

    /// The conversations messages wait for on this phone.
    @MainActor private static var chats: Set<String> = {
        let kept = UserDefaults.standard.dictionaryRepresentation().keys.filter { $0.hasPrefix(name("")) }
        return Set(kept.map { String($0.dropFirst(name("").count)) })
    }()

    /// Those of them that were on this computer.
    @MainActor static func waiting(on home: UUID) -> [String] {
        chats.filter { ChatWriting.of($0).outbox.contains { $0.home == home } }.sorted()
    }

    /// Those written since the app started, by their keys: of one from before nobody knows whether
    /// it had gone.
    @MainActor static var new = Set<String>()

    // MARK: Files chosen here

    /// Those of messages sent in this run: they are not read again.
    @MainActor static var held = [String: [Attachment]]()
    /// One after the other: written, read and taken away in this order.
    static let disk = DispatchQueue(label: "chat-outbox", qos: .userInitiated)
    private static var root: URL {
        .applicationSupportDirectory.appending(path: "ChatOutbox", directoryHint: .isDirectory)
    }
    private static func folder(_ key: String) -> URL { root.appending(path: key, directoryHint: .isDirectory) }
    /// Files of messages that have gone, where a run ended before it took
    /// them away: they go once, before others are written.
    @MainActor private static let swept: Void = {
        let keys = Set(chats.flatMap(entries).map(\.key))
        disk.async {
            let left = (try? FileManager.default.contentsOfDirectory(at: root, includingPropertiesForKeys: nil)) ?? []
            for folder in left where !keys.contains(folder.lastPathComponent) {
                try? FileManager.default.removeItem(at: folder)
            }
        }
    }()

    /// The files of a message, kept on this phone until it has gone.
    @MainActor static func keep(_ files: [Attachment], for key: String) {
        guard !files.isEmpty else { return }
        swept
        held[key] = files
        disk.async {
            var root = root
            let folder = folder(key)
            // Read also while the phone is locked: a message goes then too.
            try? FileManager.default.createDirectory(
                at: folder, withIntermediateDirectories: true,
                attributes: [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication])
            var values = URLResourceValues()
            values.isExcludedFromBackup = true
            try? root.setResourceValues(values)
            for (at, file) in files.enumerated() {
                try? file.bytes.write(
                    to: folder.appending(path: String(at)),
                    options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
            }
        }
    }

    /// The files chosen for a message, in their order; nil for one that is
    /// not on this phone any more.
    @MainActor static func files(of entry: Entry) async -> [Attachment?] {
        guard let names = entry.chosen else { return [] }
        if let files = held[entry.key] { return files }
        let folder = folder(entry.key)
        let read = await withCheckedContinuation { done in
            disk.async {
                done.resume(returning: names.indices.map { try? Data(contentsOf: folder.appending(path: String($0))) })
            }
        }
        let files = zip(names, read).map { name, bytes in bytes.map { Attachment(bytes: $0, name: name) } }
        if !files.contains(where: { $0 == nil }) { held[entry.key] = files.compactMap(\.self) }
        return files
    }

    /// The message has gone, or stands in its field again.
    @MainActor static func forget(_ entry: Entry) {
        guard entry.chosen != nil else { return }
        held[entry.key] = nil
        let folder = folder(entry.key)
        disk.async { try? FileManager.default.removeItem(at: folder) }
    }
}

extension ChatFeed {
    /// What stands in the field goes, whole: its words, the files chosen
    /// here, a window's quotes and files. The field is free at once: what is
    /// written while the files go up is the next message.
    func sendField(after: Bool, chat: String) {
        goOn(with: chat)
        takeAside()
        let words = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !words.isEmpty || !attached.isEmpty || !extras.empty else { return }
        Tick.light()
        problemWithSend = nil
        // Kept as a message before it leaves the field.
        send(words, chosen: attached, extras: extras, after: after, chat: chat)
        draft = ""
        attached = []
        unread = []
        writing.missing = []
        extras = ChatDraftExtras()
        sayDraft()
    }

    /// Sends with a key kept until the chat answers: after a lost connection
    /// or a restart of the app it goes again with the same key, so it is
    /// taken once.
    func send(
        _ text: String, chosen: [Attachment] = [], extras: ChatDraftExtras = ChatDraftExtras(), after: Bool,
        chat: String
    ) {
        goOn(with: chat)
        let entry = ChatOutbox.Entry(
            key: UUID().uuidString, text: text, when: after ? "after" : "now", extras: extras.empty ? nil : extras,
            chosen: chosen.isEmpty ? nil : chosen.map(\.name))
        ChatOutbox.keep(chosen, for: entry.key)
        send(entry)
    }

    /// The same for a waiting message that was changed, and for a command
    /// with words after it.
    func send(_ entry: ChatOutbox.Entry) {
        var entry = entry
        entry.home = home
        entry.folder = entry.folder ?? session.folder
        // A compaction is asked for at once, all else waits behind a card.
        if ready, asked != nil, entry.compacts != true { fieldNote = ChatWriting.queued }
        // What one says is seen to go, wherever in the conversation one was reading, and a message
        // of its own goes to the top then: its answer is read from there.
        stand.sends(entry.place == nil && entry.edits == nil && entry.compacts != true ? entry.key : nil)
        hasRead()
        // What was taken out before the next message stays out.
        if entry.place == nil, entry.edits == nil, entry.compacts != true { taken.forget() }
        ChatOutbox.new.insert(entry.key)
        writing.outbox.append(entry)
        deliver(entry)
    }

    /// One after the other, as they were written: a message whose files go
    /// up first keeps those after it. The phone may be locked, or the app left,
    /// right after Send: it goes nevertheless.
    private func deliver(_ entry: ChatOutbox.Entry) {
        let writing = writing, before = delivery
        let awake = ready ? Awake() : nil
        delivery = Task {
            await before?.value
            var going: Task<Void, Never>?
            defer {
                Task {
                    await going?.value
                    awake?.end()
                }
            }
            // Taken back meanwhile, it goes nowhere.
            var stands: Bool { writing.outbox.contains { $0.key == entry.key } }
            guard !ended, stands else { return }
            await heard(entry, writing) {
                guard let line = try await line(of: entry) else { return done(entry, writing) }
                // What the chat says to it is heard while the next one goes.
                going = Task {
                    await heard(entry, writing) {
                        guard stands else { return }
                        try await session.request(line, key: entry.key)
                        done(entry, writing)
                        tookIt()
                    }
                }
            }
        }
    }

    /// The request that sends a message, once its files are there; nil where
    /// there is nothing to send.
    private func line(of entry: ChatOutbox.Entry) async throws -> [String: Any]? {
        if let id = entry.edits {
            var line: [String: Any] = ["do": "edit", "id": id, "text": entry.text]
            let keys = keys(for: entry.text)
            if !keys.isEmpty { line["secrets"] = keys }
            return line
        }
        if entry.compacts == true { return ["do": "compact", "words": entry.text] }
        if let plan = entry.plan {
            try await session.request(["do": "option", "id": "mode", "value": plan], key: entry.key + "-m")
        }
        if let id = entry.instead {
            do {
                try await session.request(["do": "drop", "id": id], key: entry.key + "-d")
            } catch ChatFailure.refused {
                // One that is not there at all had left the queue before.
                if let went = session.item(id) {
                    if went.text == entry.text { return nil }
                    throw ChatFailure.refused(Self.wentOn)
                }
            }
        }
        let extras = entry.extras ?? ChatDraftExtras()
        var files: [Any] = extras.sent + entry.files
        let chosen = await ChatOutbox.files(of: entry)
        let bytes = chosen.reduce(0) { $0 + ($1?.bytes.count ?? 0) }
        var gone = 0
        defer { sentParts[entry.key] = nil }
        for (at, file) in chosen.enumerated() {
            let failed = String(localized: "\(entry.chosen?[at] ?? "") could not be sent.")
            guard let file else { throw ChatFailure.refused(failed) }
            do {
                files.append(
                    try await session.upload(file, key: entry.key + "-f\(at)") { [weak self] part in
                        gone += part
                        // Of a small one nobody sees how far it is.
                        if bytes >= 256 << 10 { self?.sentParts[entry.key] = min(1, Double(gone) / Double(bytes)) }
                    })
            } catch ChatFailure.refused(let why) {
                throw ChatFailure.refused(failed + " " + ChatWords.local(why))
            } catch ChatFailure.malformed {
                throw ChatFailure.refused(failed)
            }
        }
        var line: [String: Any] = ["do": "send", "text": extras.quoted(entry.text), "files": files, "when": entry.when]
        let keys = keys(for: entry.text)
        if !keys.isEmpty { line["secrets"] = keys }
        line["place"] = entry.place
        line["hold"] = entry.hold
        line["instead"] = entry.replaces
        line["in"] = entry.folder
        return line
    }

    /// What is done for a message, and what the chat said where it did not
    /// take it: then it is where it was written, whole.
    private func heard(
        _ entry: ChatOutbox.Entry, _ writing: ChatWriting, _ work: @MainActor () async throws -> Void
    ) async {
        do {
            try await work()
        } catch ChatFailure.refused(let why) {
            let files = await ChatOutbox.files(of: entry).compactMap(\.self)
            // Once, also where two windows sent it.
            guard writing.outbox.contains(where: { $0.key == entry.key }) else { return }
            problemWithSend = why
            Tick.failed()
            sentOff = nil
            if fieldNote == ChatWriting.queued { fieldNote = nil }
            // The one whose place it was to take stands there still, with the same words.
            if entry.replaces == nil {
                giveBack(ChatShared(entry.typed, entry.extras ?? ChatDraftExtras()), files: files)
                if writing !== self.writing { fieldNote = ChatWriting.moved }
            }
            done(entry, writing)
        } catch {}
    }

    /// Whether one that waits for the connection can be changed or taken back.
    func waitsHere(_ entry: ChatOutbox.Entry) -> Bool { !ready && entry.edits == nil && entry.instead == nil }

    /// It went over a connection that was lost before the chat answered: it may have arrived.
    func mayHaveGone(_ entry: ChatOutbox.Entry) -> Bool {
        session.went.contains(entry.key) || !ChatOutbox.new.contains(entry.key)
    }

    /// Its words and files stand in the field again, before what is written there.
    func edit(_ entry: ChatOutbox.Entry) {
        let writing = writing
        Task {
            let files = await ChatOutbox.files(of: entry).compactMap(\.self)
            // The connection may be back, and it has gone.
            guard waitsHere(entry), writing.outbox.contains(where: { $0.key == entry.key }) else { return }
            session.drop(entry.key)
            giveBack(ChatShared(entry.typed, entry.extras ?? ChatDraftExtras()), files: files)
            done(entry, writing)
            goesOn = true
        }
    }

    /// It goes nowhere, and Undo brings it back (`ChatTaken`): its files stay as long.
    func takeOut(_ entry: ChatOutbox.Entry) {
        guard waitsHere(entry), let at = writing.outbox.firstIndex(where: { $0.key == entry.key }) else { return }
        let mayHaveGone = mayHaveGone(entry)
        session.drop(entry.key)
        writing.outbox.remove(at: at)
        tookOut(entry, dismissed: mayHaveGone)
    }

    private func done(_ entry: ChatOutbox.Entry, _ writing: ChatWriting) {
        writing.outbox.removeAll { $0.key == entry.key }
        ChatOutbox.forget(entry)
    }

    /// Words and files that did not go, in the field again: before what was
    /// written there since. While a waiting message is changed there, the
    /// words wait with what stood in the field before it.
    func giveBack(_ given: ChatShared, files: [Attachment] = []) {
        if let editing {
            self.editing?.before = ChatWriting.joined([given.text, editing.before])
            self.editing?.card = nil
        } else {
            draft = ChatWriting.joined([given.text, draft])
        }
        extras = ChatShared("", given.extras).with(ChatShared("", extras)).extras
        attached = files + attached
        typed()
    }

    /// The same for what was written elsewhere for a chat that begins with it.
    func writeAgain(_ words: String, files: [Attachment], chat: String) {
        goOn(with: chat)
        giveBack(ChatShared(words), files: files)
    }

    /// Its Terminal is gone: nothing goes from here any more, and what did
    /// not go stays kept, what was written for its question with it.
    func end() {
        ended = true
        keys.forgetAll()
        talk.stop()
        aloud?.end()
        detach()
        fetched.end()
        plays.end()
        for one in inner {
            one.feed.fetched.end()
            one.feed.plays.end()
        }
        questionsEnd()
        session.giveUp(CancellationError())
    }

    /// After the app started again: what waited goes, with its keys. Once
    /// for a conversation; what is written later goes by itself.
    func resume(chat: String) {
        guard resumed != chat else { return }
        resumed = chat
        goOn(with: chat)
        for entry in writing.outbox { deliver(entry) }
    }
}

extension ChatSession {
    /// What a person says, with the folder that the screen shows (0.50): where the
    /// conversation works in another by the time it comes, it goes there by its own Send alone.
    func seen(_ line: [String: Any]) -> [String: Any] { line.merging(folder.map { ["in": $0] } ?? [:]) { $1 } }

    /// A file for a message: its bytes in parts under 3 MB, then its id.
    /// Asked again with the same key, no part is taken twice.
    func upload(
        _ attachment: Attachment, key: String = UUID().uuidString, went: @MainActor (Int) -> Void = { _ in }
    ) async throws -> String {
        let answer = try await request(
            [
                "do": "file", "name": attachment.name, "type": attachment.type, "bytes": attachment.bytes.count,
            ], key: key)
        guard let id = answer["file"]?.string else { throw ChatFailure.malformed }
        var offset = 0
        while offset < attachment.bytes.count {
            let end = min(attachment.bytes.count, offset + (2 << 20))
            try await request(
                ["do": "part", "file": id, "data": attachment.bytes[offset..<end].base64EncodedString()],
                key: "\(key)-\(id)-\(offset)")
            went(end - offset)
            offset = end
        }
        return id
    }
}
