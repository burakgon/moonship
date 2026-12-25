import Foundation
import MoonshipBridge
import SwiftUI
import Testing

@testable import Moonship

/// A computer's files in memory, for drafts to be read and saved on.
@MainActor private final class Desk: SourceDesk {
    var open = true
    /// What each file holds, by the bytes of its whole path.
    private var held = [Data: String]()
    /// Another one with every write, also of the same text.
    private var writes = [Data: Int]()
    var editable = true
    /// The files are held no more: the project changed under them.
    var lost = false
    /// What the next write meets instead of being done, and whether it is
    /// done all the same.
    var trouble: (any Error)?
    var arrives = false
    /// What the next read meets.
    var silence: (any Error)?
    /// Done before the next write is, as by another program there.
    var before: (() -> Void)?
    /// Holds writes back until it is opened.
    var gate: AsyncStream<Void>?
    private(set) var reads = 0
    private(set) var sent = [String]()

    func text(at path: String) -> String? { held[Data(path.utf8)] }

    func put(_ text: String, at path: String) {
        held[Data(path.utf8)] = text
        writes[Data(path.utf8), default: 0] += 1
    }

    func delete(_ path: String) { held[Data(path.utf8)] = nil }

    private func revision(_ whole: String) -> Data {
        text(at: whole) == nil ? Data() : Data("\(writes[Data(whole.utf8)] ?? 0)".utf8)
    }

    private func file(_ path: String, at whole: String) throws -> SourceFile {
        guard let text = text(at: whole) else { throw SourceGone() }
        return SourceFile(path: path, text: text, revision: revision(whole), editable: editable, hand: .none)
    }

    func start(_ path: String, root: String = "/orbit") throws -> ProjectDraft {
        ProjectDraft(try file(path, at: root + "/" + path), root: root)
    }

    func holds(_ file: SourceFile) -> Bool {
        if case .kept = file.hand { return false }
        return !lost
    }

    func read(_ draft: ProjectDraft) async throws -> SourceFile {
        reads += 1
        if let silence {
            self.silence = nil
            throw silence
        }
        return try file(draft.file.path, at: draft.whole)
    }

    func write(_ text: String, over old: SourceFile, of draft: ProjectDraft) async throws -> SourceFile {
        if let gate { for await _ in gate { break } }
        before?()
        before = nil
        guard revision(draft.whole) == old.revision else { throw ProjectFileIssue.conflict }
        if let trouble {
            self.trouble = nil
            if arrives { put(text, at: draft.whole) }
            throw trouble
        }
        sent.append(text)
        put(text, at: draft.whole)
        return try file(draft.file.path, at: draft.whole)
    }
}

/// The view that a page made of a file's text.
@MainActor private final class Made { var editor: UITextView? }

/// Waits until it holds, up to two seconds.
@MainActor private func until(_ holds: () -> Bool) async {
    for _ in 0..<400 where !holds() { try? await Task.sleep(for: .milliseconds(5)) }
}

private func profile(_ id: UUID = UUID()) -> Profile {
    Profile(
        id: id, name: "Lab", endpoint: Endpoint(host: "fixture.invalid", user: "alex", fingerprints: ["verified"]),
        installation: Data(repeating: 1, count: 16), keeper: Data(repeating: 2, count: 12))
}

@Suite(.serialized) @MainActor
struct FilesTests {
    // MARK: What was not made

    @Test func theNameOfWhatWasNotMadeIsAskedForAgain() async throws {
        let host = Computer(profile())
        let terminal = Terminal(id: 1, host: host)
        host.terminals = [1: terminal]
        let files = terminal.files
        let folder = files.listing("/orbit")
        files.make(.folder)
        #expect(files.name.isEmpty)
        files.makeFolder("drafts", in: folder)
        await until { files.issue != nil }
        #expect(files.issue != nil)
        files.makeFile("notes/today", in: folder) { _ in }
        // Each in its own question, and only once: it may be meant no more.
        files.make(.file)
        #expect(files.name == "notes/today")
        files.make(.folder)
        #expect(files.name == "drafts")
        files.make(.folder)
        #expect(files.name.isEmpty)
    }

    /// Where a line may end in a name that has several at the largest text sizes.
    @Test func aLongNameEndsItsLinesBetweenItsParts() {
        let cut = { (name: String) in FileName.parts(name).replacingOccurrences(of: "\u{200B}", with: "|") }
        #expect(cut("README.md") == "README.|md")
        #expect(cut("LiveActivityController.swift") == "Live|Activity|Controller.|swift")
        #expect(cut("values-tr_2.xml") == "values-|tr_|2.|xml")
        #expect(cut(".gitignore") == ".gitignore")
        #expect(cut("a..b") == "a..|b")
        #expect(cut("Makefile") == "Makefile")
    }

    @Test func aCopyThatWasRefusedKeepsItsName() throws {
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let draft = try desk.start("a.txt")
        #expect(draft.copyName() == "a-copy.txt")
        draft.refusedCopy = "a/b.txt"
        #expect(draft.copyName() == "a/b.txt" && draft.copyName() == "a-copy.txt")
    }

    // MARK: A draft and its file

    @Test func aSaveWritesOverWhatWasReadAndKeepsWhatIsTypedMeanwhile() async throws {
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let draft = try desk.start("a.txt")
        #expect(!draft.changed && !draft.savable)
        draft.save(on: desk)
        #expect(!draft.saving)
        draft.text = "one\ntwo\n"
        #expect(draft.savable)
        let (gate, opener) = AsyncStream.makeStream(of: Void.self)
        desk.gate = gate
        draft.save(on: desk)
        #expect(draft.saving)
        draft.text = "one\ntwo\nthree\n"
        opener.yield()
        await until { !draft.saving }
        #expect(desk.text(at: "/orbit/a.txt") == "one\ntwo\n")
        #expect(draft.changed && draft.file.text == "one\ntwo\n" && draft.text == "one\ntwo\nthree\n")
        desk.gate = nil
        draft.save(on: desk)
        await until { !draft.saving }
        #expect(!draft.changed && draft.message == nil)
        #expect(desk.text(at: "/orbit/a.txt") == "one\ntwo\nthree\n" && desk.reads == 0)
    }

    @Test func anotherTextThereIsNeverWrittenOverAndBothStayWithinReach() async throws {
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        for load in [false, true] {
            desk.put("one\n", at: "/orbit/a.txt")
            let draft = try desk.start("a.txt")
            draft.text = "mine\n"
            desk.put("theirs\n", at: "/orbit/a.txt")
            draft.save(on: desk)
            await until { !draft.saving }
            #expect(draft.comparing?.text == "theirs\n" && draft.text == "mine\n")
            #expect(desk.text(at: "/orbit/a.txt") == "theirs\n" && !draft.savable)
            // Until it is chosen, Save does nothing.
            draft.save(on: desk)
            #expect(!draft.saving)
            draft.resolve(load: load)
            #expect(draft.comparing == nil)
            if load {
                #expect(draft.text == "theirs\n" && !draft.changed && draft.notice == .loaded)
                // Taken back, it is to be chosen between the two again.
                draft.restore()
                #expect(draft.text == "mine\n" && draft.changed && !draft.savable)
                #expect(draft.comparing?.text == "theirs\n" && draft.notice == nil)
                draft.resolve(load: false)
                #expect(draft.text == "mine\n" && draft.savable)
            } else {
                #expect(draft.text == "mine\n" && draft.changed)
            }
            #expect(desk.text(at: "/orbit/a.txt") == "theirs\n")
            draft.save(on: desk)
            await until { !draft.saving }
            #expect(desk.text(at: "/orbit/a.txt") == "mine\n" && !draft.changed)
        }
    }

    @Test func aFileThatWasOnlyTouchedIsSavedWithoutAQuestion() async throws {
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let draft = try desk.start("a.txt")
        draft.text = "mine\n"
        desk.put("one\n", at: "/orbit/a.txt")
        draft.save(on: desk)
        await until { !draft.saving }
        #expect(desk.text(at: "/orbit/a.txt") == "mine\n" && !draft.changed && draft.comparing == nil)
        // The way it was read is lost, as when the branch changed: it is read anew.
        draft.text = "mine again\n"
        desk.lost = true
        draft.save(on: desk)
        await until { !draft.saving }
        #expect(desk.text(at: "/orbit/a.txt") == "mine again\n" && !draft.changed)
    }

    @Test func aSaveWithNoAnswerIsLookedAtBeforeAnythingIsSaid() async throws {
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let draft = try desk.start("a.txt")
        // It arrived, only its answer did not.
        draft.text = "mine\n"
        desk.trouble = ProjectFileIssue.unknown
        desk.arrives = true
        draft.save(on: desk)
        await until { !draft.saving }
        #expect(!draft.changed && draft.message == nil && !draft.needsCheck)
        // It did not arrive: that is said, and the draft waits for another Save.
        draft.text = "mine again\n"
        desk.trouble = ProjectFileIssue.unknown
        desk.arrives = false
        draft.save(on: desk)
        await until { !draft.saving }
        #expect(draft.changed && draft.message != nil && draft.comparing == nil && draft.savable)
        draft.save(on: desk)
        await until { !draft.saving }
        #expect(desk.text(at: "/orbit/a.txt") == "mine again\n" && !draft.changed && draft.message == nil)
    }

    @Test func aSaveLostWithTheConnectionIsSettledOnceTheComputerAnswers() async throws {
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let draft = try desk.start("a.txt")
        draft.text = "mine\n"
        desk.trouble = ProjectFileIssue.unknown
        desk.arrives = true
        desk.silence = ProjectFileIssue.offline
        draft.save(on: desk)
        await until { !draft.saving }
        #expect(draft.changed && draft.needsCheck && draft.message != nil)
        // More is typed over what may be there: that is this draft's own
        // earlier text, and no conflict.
        draft.text = "mine and more\n"
        draft.check(on: desk, quiet: true)
        await until { !draft.checking }
        #expect(draft.comparing == nil && draft.changed && !draft.needsCheck && draft.text == "mine and more\n")
        draft.save(on: desk)
        await until { !draft.saving }
        #expect(desk.text(at: "/orbit/a.txt") == "mine and more\n")
    }

    @Test func aFileThatIsGoneCanBeWrittenAnewFromItsDraft() async throws {
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let draft = try desk.start("a.txt")
        draft.text = "mine\n"
        desk.delete("/orbit/a.txt")
        draft.check(on: desk, quiet: true)
        await until { !draft.checking }
        #expect(draft.gone && draft.text == "mine\n" && !draft.savable)
        draft.resolve(load: false)
        #expect(!draft.gone && draft.savable && draft.file.isNew)
        draft.save(on: desk)
        await until { !draft.saving }
        #expect(desk.text(at: "/orbit/a.txt") == "mine\n" && !draft.changed && !draft.file.isNew)
    }

    @Test func aQuietLookShowsWhatIsThereNowOnlyWhereNothingIsWritten() async throws {
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let draft = try desk.start("a.txt")
        desk.put("two\n", at: "/orbit/a.txt")
        let shown = draft.generation
        draft.check(on: desk, quiet: true)
        await until { !draft.checking }
        #expect(draft.text == "two\n" && !draft.changed && draft.generation != shown && draft.notice == nil)
        draft.text = "mine\n"
        desk.put("three\n", at: "/orbit/a.txt")
        draft.check(on: desk, quiet: true)
        await until { !draft.checking }
        #expect(draft.text == "mine\n" && draft.comparing?.text == "three\n")
        // Asked for, it says that it was done; with no computer in reach, why not.
        draft.resolve(load: true)
        draft.check(on: desk)
        await until { !draft.checking }
        #expect(draft.notice == .checked)
        desk.open = false
        draft.check(on: desk, quiet: true)
        #expect(draft.message == nil)
        draft.check(on: desk)
        #expect(draft.message != nil && !draft.checking)
    }

    @Test func aFileThatIsReadOnlyOrCannotBeReplacedOffersACopy() async throws {
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let draft = try desk.start("a.txt")
        draft.text = "mine\n"
        desk.trouble = ProjectFileIssue.protected
        draft.save(on: desk)
        await until { !draft.saving }
        #expect(draft.changed && draft.message != nil && draft.copyHelps)
        // What was said was of the text before.
        draft.text = "mine and more\n"
        #expect(draft.message == nil && !draft.copyHelps)
        desk.editable = false
        let closed = try desk.start("a.txt")
        closed.text = "mine\n"
        #expect(!closed.savable)
    }

    @Test func aDraftThatWasDiscardedComesBackAsItWas() throws {
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let draft = try desk.start("a.txt")
        draft.text = "mine\n"
        draft.discard()
        #expect(draft.text == "one\n" && !draft.changed && draft.notice == .discarded)
        draft.restore()
        #expect(draft.text == "mine\n" && draft.savable && draft.notice == nil && draft.previous == nil)
        // Written by another meanwhile, it is not written over unasked.
        draft.discard()
        desk.put("theirs\n", at: "/orbit/a.txt")
        draft.meet(try desk.start("a.txt").file)
        #expect(draft.text == "theirs\n" && !draft.changed)
        draft.restore()
        #expect(draft.text == "mine\n" && draft.comparing?.text == "theirs\n" && !draft.savable)
    }

    // MARK: What stays on this device

    private struct Place {
        let folder = URL.temporaryDirectory.appending(path: "files-" + UUID().uuidString, directoryHint: .isDirectory)
        let key = "test-files-\(UUID().uuidString)"
        /// The archive as a launch of its own finds it.
        func archive() -> FileArchive { FileArchive(folder: folder, keyName: key) }
        func clear() {
            try? Vault.delete(key)
            try? FileManager.default.removeItem(at: folder)
        }
        var files: [URL] {
            let all = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil)
            return (all?.allObjects as? [URL] ?? []).filter { $0.pathExtension == "draft" }
        }
    }

    @Test func aDraftOutlivesThePageTheConnectionAndTheApp() async throws {
        let place = Place()
        defer { place.clear() }
        let desk = Desk()
        desk.put("one\ntwo\n", at: "/orbit/src/a.txt")
        let host = profile()
        let shelf = FileShelf(host.id, archive: place.archive())
        await shelf.open(for: host)
        let draft = shelf.one(try desk.start("src/a.txt"))
        #expect(shelf.drafts.isEmpty)
        draft.text = "one\nconfidential-Şubat\n"
        draft.moved(to: NSRange(location: 6, length: 0))
        #expect(shelf.drafts.count == 1 && shelf.draft(at: "/orbit/src/a.txt") === draft)
        // It is kept while the typing goes on, not only once it rests.
        for turn in 0..<200 where place.files.isEmpty {
            draft.text += turn.isMultiple(of: 2) ? "x" : ""
            try await Task.sleep(for: .milliseconds(20))
        }
        #expect(!place.files.isEmpty)
        draft.text = "one\nconfidential-Şubat\n"
        shelf.flush()
        try await Task.sleep(for: .milliseconds(60))
        #expect(shelf.drafts(under: "/orbit").count == 1 && shelf.drafts(under: "/orb").isEmpty)
        let sealed = try Data(contentsOf: try #require(place.files.first))
        #expect(sealed.range(of: Data("confidential".utf8)) == nil && sealed.range(of: Data("a.txt".utf8)) == nil)
        #expect(try place.folder.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup == true)

        // The app was closed, and there is no computer: it opens all the same.
        let again = FileShelf(host.id, archive: place.archive())
        await again.open(for: host)
        let back = try #require(again.draft(at: "/orbit/src/a.txt"))
        #expect(back.id == draft.id && back.text == "one\nconfidential-Şubat\n" && back.file.text == "one\ntwo\n")
        #expect(back.selection.location == 6 && back.changed && back.name == "a.txt")
        // It is read again before anything is written over it.
        #expect(desk.reads == 0)
        back.save(on: desk)
        await until { !back.saving }
        #expect(desk.reads == 1 && desk.text(at: "/orbit/src/a.txt") == "one\nconfidential-Şubat\n")
        await until { place.files.isEmpty }
        #expect(again.drafts.isEmpty && place.files.isEmpty)
    }

    @Test func aDraftKeptBeforeAnotherWroteTheFileMeetsItsTextFirst() async throws {
        let place = Place()
        defer { place.clear() }
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let host = profile()
        let shelf = FileShelf(host.id, archive: place.archive())
        await shelf.open(for: host)
        let draft = shelf.one(try desk.start("a.txt"))
        draft.text = "mine\n"
        shelf.flush()
        await until { !place.files.isEmpty }
        desk.put("theirs\n", at: "/orbit/a.txt")
        let again = FileShelf(host.id, archive: place.archive())
        await again.open(for: host)
        let back = try #require(again.drafts.first)
        back.save(on: desk)
        await until { !back.saving }
        #expect(back.comparing?.text == "theirs\n" && back.text == "mine\n")
        #expect(desk.text(at: "/orbit/a.txt") == "theirs\n" && desk.sent.isEmpty)
    }

    @Test func draftsGoWithADeletedFileOrWithTheComputerAndWithNothingElse() async throws {
        let place = Place()
        defer { place.clear() }
        let host = profile()
        let other = profile()
        let archive = place.archive()
        let shelf = FileShelf(host.id, archive: archive)
        await shelf.open(for: host)
        let apart = FileShelf(other.id, archive: archive)
        await apart.open(for: other)
        let new = shelf.one(ProjectDraft(.new("/home/new.txt"), root: ""))
        shelf.note(new)
        #expect(new.changed && new.savable)
        let draft = apart.one(ProjectDraft(.new("/home/new.txt"), root: ""))
        draft.text = "elsewhere"
        shelf.flush()
        apart.flush()
        await until { place.files.count == 2 }
        #expect(place.files.count == 2)
        // A new file that is discarded is nowhere; what was written comes back.
        new.text = "mine"
        new.discard()
        #expect(shelf.drafts.isEmpty && new.text == "mine")
        await until { place.files.count == 1 }
        new.restore()
        #expect(shelf.drafts.count == 1)
        shelf.flush()
        await until { place.files.count == 2 }
        // The computer went, its drafts with it: what comes late writes nothing.
        try await archive.forget(host.id)
        new.text = "late"
        shelf.flush()
        try await Task.sleep(for: .milliseconds(60))
        #expect(place.files.count == 1)
        #expect(try await place.archive().drafts(of: other.id).map(\.text) == ["elsewhere"])
    }

    @Test func aDraftOfAnotherAccountOrThatCannotBeOpenedHoldsNoneBack() async throws {
        let place = Place()
        defer { place.clear() }
        let host = profile()
        let shelf = FileShelf(host.id, archive: place.archive())
        await shelf.open(for: host)
        for name in ["a", "b"] {
            let draft = shelf.one(ProjectDraft(.new("/home/\(name)"), root: ""))
            draft.text = name
        }
        shelf.flush()
        await until { place.files.count == 2 }
        try Data("not a draft".utf8).write(to: place.files[0].deletingLastPathComponent().appending(path: UUID().uuidString + ".draft"))
        let again = FileShelf(host.id, archive: place.archive())
        await again.open(for: host)
        #expect(again.drafts.count == 2)
        // The same address, and another person or another computer behind it.
        var someone = host
        someone.endpoint.user = "someone"
        let foreign = FileShelf(host.id, archive: place.archive())
        await foreign.open(for: someone)
        #expect(foreign.drafts.isEmpty)
        var replaced = host
        replaced.installation = Data(repeating: 9, count: 16)
        replaced.endpoint.fingerprints = ["other"]
        let moved = FileShelf(host.id, archive: place.archive())
        await moved.open(for: replaced)
        #expect(moved.drafts.isEmpty && place.files.count == 3)
    }

    @Test func aDraftThisDeviceCouldNotKeepIsTriedAgain() async throws {
        let place = Place()
        defer { place.clear() }
        let host = profile()
        let shelf = FileShelf(host.id, archive: place.archive())
        await shelf.open(for: host)
        // Something else stands where the drafts go.
        try Data().write(to: place.folder)
        let first = shelf.one(ProjectDraft(.new("/home/a"), root: ""))
        first.text = "a"
        shelf.flush()
        await until { shelf.issue != nil }
        #expect(shelf.issue != nil && first.text == "a" && shelf.drafts.count == 1)
        try FileManager.default.removeItem(at: place.folder)
        // Another one that is kept does not hide that this one is not.
        let second = shelf.one(ProjectDraft(.new("/home/b"), root: ""))
        second.text = "b"
        await until { place.files.count == 1 }
        #expect(shelf.issue != nil)
        shelf.flush()
        await until { place.files.count == 2 && shelf.issue == nil }
        #expect(place.files.count == 2 && shelf.issue == nil)
    }

    @Test func aFileOpenedTwiceIsOneDraft() async throws {
        let place = Place()
        defer { place.clear() }
        let desk = Desk()
        desk.put("one\n", at: "/orbit/a.txt")
        let host = profile()
        let shelf = FileShelf(host.id, archive: place.archive())
        await shelf.open(for: host)
        let first = shelf.one(try desk.start("a.txt"))
        // Read again meanwhile, it shows what is there now.
        desk.put("two\n", at: "/orbit/a.txt")
        let second = shelf.one(try desk.start("a.txt"))
        #expect(first === second && first.text == "two\n")
        // Another name for a person's eye, and another file on the computer.
        desk.put("x", at: "/orbit/e\u{301}.txt")
        desk.put("y", at: "/orbit/\u{e9}.txt")
        let apart = [shelf.one(try desk.start("e\u{301}.txt")), shelf.one(try desk.start("\u{e9}.txt"))]
        #expect(apart[0] !== apart[1] && apart[0].text == "x" && apart[1].text == "y")
        first.text = "mine\n"
        desk.put("theirs\n", at: "/orbit/a.txt")
        #expect(shelf.one(try desk.start("a.txt")).comparing?.text == "theirs\n")
        #expect(first.text == "mine\n")
    }

    // MARK: A folder

    @Test func aFolderKeepsItsRowsWithoutAnAnswerAndSaysWhyItHasNone() async throws {
        let listing = FolderListing(".")
        let rows = [
            FolderRow(path: "/home/alex/src", kind: .folder), FolderRow(path: "/home/alex/.env", kind: .file, size: 4),
            FolderRow(path: "/home/alex/a.txt", kind: .file, size: 4),
        ]
        await listing.read { throw BridgeFailure.disconnected } missing: { _ in false }
        #expect(listing.rows == nil && listing.trouble == .offline)
        await listing.read { ("/home/alex", rows) } missing: { _ in false }
        #expect(listing.path == "/home/alex" && listing.trouble == nil && listing.hidden == 1)
        #expect(listing.shown(hidden: false).map(\.name) == ["src", "a.txt"] && listing.shown(hidden: true).count == 3)
        await listing.read { throw BridgeFailure.disconnected } missing: { _ in false }
        #expect(listing.rows?.count == 3 && listing.trouble == nil)
        await listing.read { throw BridgeFailure.overflow } missing: { _ in false }
        #expect(listing.rows == nil && listing.trouble == .tooMany && listing.shown(hidden: true).isEmpty)
        await listing.read { throw BridgeFailure.remote("Permission denied") } missing: { _ in false }
        #expect(listing.trouble == .closed("Permission denied"))
        await listing.read { throw BridgeFailure.remote("No such file") } missing: { $0 == "/home/alex" }
        #expect(listing.trouble == .gone)
        await listing.read { ("/home/alex", []) } missing: { _ in false }
        #expect(listing.rows == [] && listing.trouble == nil)
    }

    @Test func aFolderOpensAgainAtTheRowItWasScrolledTo() {
        let listing = FolderListing("/a")
        let rows = (0..<40).map { FolderRow(path: "/a/" + ($0 == 0 ? ".hidden" : "\($0)"), kind: .file) }
        listing.take("/a", rows)
        listing.inSight = Set(rows[12...20].map(\.id))
        listing.rested(hidden: false)
        #expect(listing.top == rows[12].id)
        // At its beginning, what stands over the rows is in sight as well.
        listing.inSight = Set(rows[1...9].map(\.id))
        listing.rested(hidden: false)
        #expect(listing.top == nil)
        listing.rested(hidden: true)
        #expect(listing.top == rows[1].id)
        // On its way out its page shows none of them, and the place stays.
        listing.inSight = []
        listing.rested(hidden: true)
        #expect(listing.top == rows[1].id)
    }

    @Test func aFolderTellsOfTheDraftsNoRowOfItShows() {
        func draft(_ path: String) -> ProjectDraft { ProjectDraft(.new(path), root: "") }
        let new = draft("/a/new.txt")
        let there = draft("/a/there.txt")
        let hidden = draft("/a/.env")
        let drafts = [new, there, hidden, draft("/a/b/deep.txt"), draft("/other.txt")]
        let listing = FolderListing("/a")
        // Not read yet, nobody knows which rows it has.
        #expect(listing.unlisted(drafts, hidden: false).isEmpty)
        listing.take("/a", [FolderRow(path: "/a/there.txt", kind: .file), FolderRow(path: "/a/.env", kind: .file)])
        #expect(listing.unlisted(drafts, hidden: false).map(\.id) == [new.id, hidden.id])
        #expect(listing.unlisted(drafts, hidden: true).map(\.id) == [new.id])
        listing.take("/a", [])
        #expect(listing.unlisted(drafts, hidden: false).map(\.id) == [new.id, there.id, hidden.id])
    }

    @Test func aLateAnswerDoesNotTakeANewOnesPlace() async throws {
        let listing = FolderListing("/a")
        let (gate, opener) = AsyncStream.makeStream(of: Void.self)
        let late = Task {
            await listing.read {
                for await _ in gate { break }
                return ("/a", [FolderRow(path: "/a/old", kind: .file)])
            } missing: { _ in false }
        }
        await Task.yield()
        await listing.read { ("/a", [FolderRow(path: "/a/new", kind: .file)]) } missing: { _ in false }
        opener.yield()
        await late.value
        #expect(listing.rows?.map(\.name) == ["new"])
    }

    @Test func aRowSaysItsSizeAndItsAgeInWords() {
        let now = Date(timeIntervalSince1970: 1_780_000_000)
        let sizes: [(UInt64, String)] = [
            (0, "0 B"), (212, "212 B"), (999, "999 B"), (1200, "1.2 KB"), (48_000, "48 KB"), (999_600, "1 MB"),
            (1_240_000, "1.2 MB"), (50_331_648, "50 MB"), (3_400_000_000, "3.4 GB"),
        ]
        let point = Locale.current.decimalSeparator ?? "."
        for (bytes, words) in sizes {
            #expect(FileWords.size(bytes) == words.replacingOccurrences(of: ".", with: point))
        }
        func age(_ seconds: Double) -> String { FileWords.age(now.addingTimeInterval(-seconds), now: now) }
        #expect(age(-90) == String(localized: "now") && age(130) == ConversationAge.words(seconds: 130))
        #expect(age(3 * 86_400 + 3600).hasPrefix("3 ") && age(15 * 86_400).hasPrefix("2 "))
        #expect(age(65 * 86_400).hasPrefix("2 ") && age(800 * 86_400).hasPrefix("2 "))
        // Days, weeks, months and years are said apart, with one space.
        let said = [3.1, 15, 65, 800].map { age($0 * 86_400) }
        #expect(Set(said.map { $0.split(separator: " ").last }).count == 4)
        #expect(said.allSatisfy { $0.split(separator: " ").count == 2 })
        let row = FolderRow(path: "/a/b.txt", kind: .file, size: 212, date: now.addingTimeInterval(-130))
        #expect(row.detail(now: now) == "212 B · " + age(130))
        #expect(FolderRow(path: "/a/b", kind: .folder, size: 96, date: now).detail(now: now).isEmpty)
        #expect(FolderRow(path: "/a/b.txt", kind: .file, size: 2, place: "src/list").detail(now: now) == "src/list")
    }

    @Test func aRefusalIsToldInAFewWords() {
        #expect(FileWords.short("row.rs") == "row.rs")
        let name = FileWords.short("Çok uzun bir dosya adı ki satıra sığmıyor (gözden geçirilmiş).md")
        #expect(name.count == 26 && name.hasPrefix("Çok uzun bir") && name.hasSuffix("çirilmiş).md"))
        let refused = ProjectCopy.message(BridgeFailure.remote("Permission denied"))
        #expect(refused == String(localized: "This account has no permission for it."))
        #expect(ProjectCopy.message(BridgeFailure.remote("Disk quota exceeded")) == "Disk quota exceeded")
    }

    @Test func onlyWhatCannotBeTextIsLookedAtInsteadOfOpened() {
        func row(_ name: String) -> FolderRow { FolderRow(path: "/a/" + name, kind: .file) }
        for name in ["a.png", "a.JPG", "a.pdf", "a.mov", "a.mp3", "a.zip"] { #expect(row(name).isPicture, "\(name)") }
        // Some source code has the ending of a film or of a sound.
        for name in ["a.svg", "a.rs", "a.md", "a.ts", "b.MTS", "test.exs", "Makefile", ".env", "a.json", "a.html"] {
            #expect(!row(name).isPicture, "\(name)")
            #expect(row(name).symbol == "doc.text", "\(name)")
        }
        #expect(!FolderRow(path: "/a/b.png", kind: .link).isPicture && !FolderRow(path: "/a/b.png", kind: .folder).isPicture)
        #expect(row("a.png").symbol == "photo" && row("a.mov").symbol == "film" && row("a.mp3").symbol == "waveform")
    }

    @Test func theWayUpEndsAtTheHomeFolderOrAtTheTop() {
        #expect(FolderPath.chain("/Users/a/Developer/orbit", home: "/Users/a") == ["/Users/a/Developer/orbit", "/Users/a/Developer", "/Users/a"])
        #expect(FolderPath.chain("/Users/a", home: "/Users/a") == ["/Users/a", "/Users", "/"])
        #expect(FolderPath.chain("/Users/ab/x", home: "/Users/a") == ["/Users/ab/x", "/Users/ab", "/Users", "/"])
        #expect(FolderPath.chain("/etc", home: nil) == ["/etc", "/"] && FolderPath.chain("/", home: "/Users/a") == ["/"])
        #expect(FolderPath.chain(".", home: nil) == ["."])
        #expect(FolderPath.from("/a/b", "/a/b/c/d") == "c/d" && FolderPath.from("/", "/a") == "a")
        #expect(FolderPath.from("/a/b", "/a/bc") == nil && FolderPath.from("/a/b", "/a/b") == nil)
        #expect(FolderPath.join("/", "a") == "/a" && FolderPath.join("/a", "b") == "/a/b")
        #expect(FolderPath.holds("/a", "/a") && FolderPath.holds("/", "/a") && !FolderPath.holds("/a", "/ab"))
        #expect(FolderPath.name("/") == "/" && FolderPath.name("/a/b") == "b")
    }

    @Test func aNameThatBeginsWithTheWordsComesFirst() async {
        let rows = ["arrow.rs", "Row.rs", "İlk satır.txt", "row_view.rs", "mod.rs"].map {
            FolderRow(path: "/a/" + $0, kind: .file)
        }
        #expect(await FoundFiles.match(rows, ProjectQuery("ROW").term).map(\.name) == ["Row.rs", "row_view.rs", "arrow.rs"])
        #expect(await FoundFiles.match(rows, ProjectQuery("ilk sat").term).map(\.name) == ["İlk satır.txt"])
        #expect(await FoundFiles.match(rows, ProjectQuery("row.rs:12").term).map(\.name) == ["Row.rs", "arrow.rs"])
        #expect(await FoundFiles.match(rows, "").count == 5)
    }

    /// The page of an open file is made anew each time its tab is come back
    /// to: the file stands where it was opened, or where its person went.
    @Test func aFileStandsWhereItWasLeftWhenItIsComeBackTo() async throws {
        let desk = Desk()
        desk.put((1...200).map { "line \($0)\n" }.joined(), at: "/orbit/a.txt")
        let draft = try desk.start("a.txt")
        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 390, height: 700)
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        func comeBack() async throws -> UITextView {
            let made = Made()
            let page = SourceEditor(
                text: Bindable(draft).text, generation: draft.generation, name: draft.name, insets: .init(),
                selection: draft.selection, top: draft.top, remember: { draft.moved(to: $0) },
                scrolled: { draft.top = $0 }, view: Binding(get: { made.editor }, set: { made.editor = $0 }),
                position: .constant(.init()), typing: .constant(false))
            window.rootViewController = UIHostingController(rootView: page.environment(Preferences.shared))
            await until { made.editor != nil }
            return try #require(made.editor)
        }
        func line(_ editor: UITextView) throws -> Int {
            #expect(editor.selectedRange == draft.selection)
            return try SourceSelection(draft.text, range: editor.selectedRange).first
        }
        #expect(try line(try await comeBack()) == 1)
        #expect(try line(try await comeBack()) == 1)
        draft.go(to: 120)
        #expect(try line(try await comeBack()) == 120)
        let editor = try await comeBack()
        #expect(try line(editor) == 120)
        editor.selectedRange = NSRange(location: SourceSelection.offset(40, in: draft.text), length: 0)
        #expect(try line(try await comeBack()) == 40)
    }

    @Test func aLongFolderKeepsItsLastParts() {
        #expect(ProjectEditor.end(of: "src/list", room: 30) == "src/list")
        #expect(ProjectEditor.end(of: "mobile/App/Kit/Colors/Parts/More", room: 20) == "…/Colors/Parts/More")
        #expect(ProjectEditor.end(of: String(repeating: "a", count: 60), room: 20) == "…/" + String(repeating: "a", count: 60))
    }

    @Test func aFileThatPassesThroughKeepsItsNameAndGoesWithItsFolder() throws {
        let file = try PassingFile.write(Data("x".utf8), named: "satır listesi.rs")
        #expect(file.lastPathComponent == "satır listesi.rs")
        #expect(try Data(contentsOf: file) == Data("x".utf8))
        #expect(try PassingFile.write(Data(), named: "satır listesi.rs") != file)
        #expect(throws: BridgeFailure.self) { try PassingFile.place(named: "../x") }
        // A name as long as a computer allows is one still.
        #expect(try PassingFile.place(named: String(repeating: "a", count: 255)).lastPathComponent.count == 255)
        PassingFile.remove(file)
        #expect(!FileManager.default.fileExists(atPath: file.deletingLastPathComponent().path))
        #expect(FileName.copy(of: "notes.md") == "notes-copy.md" && FileName.copy(of: "Makefile") == "Makefile-copy")
    }
}
