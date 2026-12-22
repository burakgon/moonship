import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// Pictures and files chosen for words that are not sent yet stay as those do
/// while the app is closed, and go with them.
@MainActor @Suite(.serialized) struct KeptFilesTests {
    init() { ChatFeed.pause = .milliseconds(20) }

    private func file(_ name: String, _ bytes: Int = 9) -> Moonship.Attachment {
        Moonship.Attachment(bytes: Data(repeating: 7, count: bytes), name: name)
    }
    private func place(_ file: Moonship.Attachment) -> URL { KeptFiles.folder.appending(path: file.id.uuidString) }

    /// Those of them that are kept, once all that was under way is done.
    private func there(_ files: [Moonship.Attachment]) -> [String] {
        KeptFiles.settle()
        ChatOutbox.disk.sync {}
        return files.filter { FileManager.default.fileExists(atPath: place($0).path) }.map(\.name)
    }

    /// A chat with files chosen for what is being written.
    private func chosen(_ files: [Moonship.Attachment]) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.feed.write("Look at this")
        talk.feed.attached = files
        return talk
    }

    @Test func filesStayWithTheirWordsAsTheAppClosesUntilTheyAreSentOrTakenOff() async throws {
        let files = [file("ring.png"), file("box.png", 4), file("notes.txt", 2)]
        let talk = try await chosen(files)
        defer { talk.end() }
        #expect(there(files) == ["ring.png", "box.png", "notes.txt"])
        let folder = try URL(filePath: KeptFiles.folder.path).resourceValues(forKeys: [.isExcludedFromBackupKey])
        #expect(folder.isExcludedFromBackup == true)
        talk.startAnew()
        try await talk.reach()
        try await talk.appear()
        #expect(talk.feed.draft == "Look at this" && talk.feed.writing.missing.isEmpty)
        #expect(
            talk.feed.attached.map(\.name) == files.map(\.name) && talk.feed.attached.map(\.bytes) == files.map(\.bytes)
        )
        try await talk.press(label: String(localized: "Remove \("notes.txt")"))
        #expect(there(files) == ["ring.png", "box.png"])
        try await talk.press("chat-send")
        try await talk.until { talk.feed.outbox.isEmpty }
        #expect(talk.files.values.sorted() == [4, 9] && there(files).isEmpty)
        // Nothing of them is there the next time.
        talk.startAnew()
        #expect(talk.feed.attached.isEmpty && talk.feed.writing.missing.isEmpty)
    }

    @Test func aFileThatIsNotHereAnyMoreIsSaidUntilAnotherIsChosen() async throws {
        let files = [file("ring.png"), file("box.png", 4)]
        let talk = try await chosen(files)
        defer { talk.end() }
        #expect(there(files).count == 2)
        try FileManager.default.removeItem(at: place(files[0]))
        talk.startAnew()
        try await talk.reach()
        try await talk.appear()
        #expect(talk.feed.attached.map(\.name) == ["box.png"])
        try await talk.until { talk.shows("chat-missing-files") }
        // Closed before anything was done about it, it is said once more.
        talk.startAnew()
        #expect(talk.feed.writing.missing.map(\.name) == ["ring.png"])
        talk.feed.target().add(file("ring.png"))
        #expect(talk.feed.writing.missing.isEmpty && talk.feed.attached.map(\.name) == ["box.png", "ring.png"])
    }

    @Test func filesGoWithTheirComputerAndWithTheirWorkspace() async throws {
        let ring = file("ring.png")
        let box = file("box.png")
        let removed = try await chosen([ring])
        let deleted = try await chosen([box])
        defer {
            removed.end()
            deleted.end()
        }
        #expect(there([ring, box]).count == 2)
        removed.fleet.remove(removed.host)
        #expect(removed.feed.attached.isEmpty && there([ring, box]) == ["box.png"])

        deleted.computer.answers["delete"] = { words in
            words.count == 2
                ? #"{"version":1,"key":"\#(ScriptedComputer.key)","workspace":"\#(ScriptedComputer.id)","name":"draw-less","folder":"deleted","branch":"topic","terminals":[5],"uncommitted":0,"commits":0,"more":0,"lost":[]}"#
                : #"{"version":1,"deleted":true,"stash":"","branch":""}"#
        }
        let bridge = try #require(deleted.host.bridge)
        let item = try #require(deleted.host.projects.row(for: 1)?.workspace)
        let plan = try await bridge.previewDeletion(item.id)
        // What goes is said before it is asked.
        #expect(WorkspaceDeletion.lines(plan, on: deleted.host).contains { $0.0 == .lost })
        _ = try await deleted.host.projects.delete(plan, on: deleted.host, over: bridge)
        #expect(deleted.feed.attached.isEmpty && there([box]).isEmpty)
    }

    @Test func noMoreIsKeptThanThereIsRoomFor() throws {
        let most = KeptFiles.most
        defer {
            KeptFiles.most = most
            KeptFiles.hold([], for: "test")
        }
        // Of one message: what fits.
        KeptFiles.most = 10
        let files = [file("a.png", 6), file("b.png", 5), file("c.png", 4), file("another's.png", 8)]
        KeptFiles.hold([Array(files[..<3]), [files[3]]], for: "test")
        let read = KeptFiles.read(files.map(KeptFile.init), for: "test")
        #expect(read.there.map(\.name) == ["a.png", "c.png", "another's.png"] && read.missing.map(\.name) == ["b.png"])
        // Of all: the oldest go.
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        for (age, name) in ["new", "old", "older"].enumerated() {
            let path = folder.appending(path: name)
            try Data(count: 6).write(to: path)
            try FileManager.default.setAttributes(
                [.modificationDate: Date.now - Double(age) * 60], ofItemAtPath: path.path)
        }
        KeptFiles.makeRoom(12, in: folder)
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path).sorted() == ["new", "old"])
    }

    @Test func whatNoWordsNameGoesAsTheAppOpens() async throws {
        let ring = file("ring.png")
        let left = file("left.png")
        let talk = try await chosen([ring])
        defer { talk.end() }
        #expect(there([ring]) == ["ring.png"])
        try left.bytes.write(to: place(left))
        KeptFiles.sweep()
        #expect(there([ring, left]) == ["ring.png"])
    }
}
