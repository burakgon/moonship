import Foundation
import Testing
import UniformTypeIdentifiers

@testable import Moonship

/// What another app shares on its way to Moonship, and what the widgets read: by the group that all of them have.
final class SystemGroupTests {
    /// A place of its own in the same group.
    private let group = SystemGroup(service: "test " + UUID().uuidString)
    private let root = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
    private let sheet: URL, app: URL

    init() throws {
        sheet = try #require(SystemIntake.folder(in: root.appending(path: "sheet", directoryHint: .isDirectory)))
        app = try #require(SystemIntake.folder(in: root.appending(path: "app", directoryHint: .isDirectory)))
    }

    deinit {
        for one in group.all() { group.drop(one.account) }
        try? FileManager.default.removeItem(at: root)
    }

    private func made(_ files: [Data], text: String = "Read this") throws -> SystemIntake {
        var intake = SystemIntake(text: text, target: .chat("c-1", token: "t-1"))
        #expect(intake.makePlace(in: sheet))
        for (number, data) in files.enumerated() {
            try data.write(to: intake.file(number, in: sheet))
            intake.files.append("file \(number).bin")
        }
        return intake
    }

    private static func chance(_ count: Int) -> Data { Data((0..<count).map { _ in UInt8.random(in: .min ... .max) }) }

    @Test func thisBuildHasARightToIt() { #expect(group.isOpen && !group.name.isEmpty) }

    @Test func theAppTakesWhatTheSheetLeftWithItsFilesWhole() throws {
        // More than two pieces, exactly one, and none at all.
        let files = [Self.chance(600_001), Self.chance(256 << 10), Data()]
        let intake = try made(files)
        #expect(intake.send(from: sheet, by: group))
        intake.remove(from: sheet)
        SystemIntake.receive(into: app, by: group)
        let took = try #require(SystemIntake.waiting(in: app).first)
        #expect(took.id == intake.id && took.text == "Read this" && took.files == intake.files && took.target == intake.target)
        for (number, data) in files.enumerated() { #expect(try Data(contentsOf: took.file(number, in: app)) == data) }
        #expect(group.all().isEmpty)
        // It is taken once.
        SystemIntake.receive(into: app, by: group)
        #expect(SystemIntake.waiting(in: app).count == 1)
    }

    @Test func nothingIsTakenBeforeAllOfItIsThere() throws {
        let intake = try made([Self.chance(300_000)])
        #expect(group.put(Data([1]), as: "intake/\(intake.id.uuidString)/0/0"))
        SystemIntake.receive(into: app, by: group)
        #expect(SystemIntake.waiting(in: app).isEmpty && group.all().count == 1)
        // The sheet was ended while it wrote.
        SystemIntake.receive(into: app, by: group, now: .now + 25 * 3_600)
        #expect(group.all().isEmpty)
    }

    @Test func oneThatCannotBeReadWaitsAndLeavesNoHalf() throws {
        let broken = try made([Self.chance(300_000)]), whole = try made([], text: "https://example.com")
        #expect(broken.send(from: sheet, by: group) && whole.send(from: sheet, by: group))
        group.drop("intake/\(broken.id.uuidString)/0/1")
        SystemIntake.receive(into: app, by: group)
        #expect(SystemIntake.waiting(in: app).map(\.id) == [whole.id])
        #expect(!FileManager.default.fileExists(atPath: broken.place(in: app).path))
        #expect(group.all().count == 2)
        SystemIntake.receive(into: app, by: group, now: .now + 8 * 86_400)
        #expect(group.all().isEmpty)
    }

    @Test func oneThatIsCalledOffLeavesNothing() async throws {
        let intake = try made([Self.chance(600_000)])
        let sends = Task.detached { [sheet, group] in
            withUnsafeCurrentTask { $0?.cancel() }
            return intake.send(from: sheet, by: group)
        }
        #expect(await sends.value == false && group.all().isEmpty)
        // And one that had gone already is taken back.
        #expect(intake.send(from: sheet, by: group) && !group.all().isEmpty)
        intake.leave(group)
        #expect(group.all().isEmpty)
    }

    @MainActor @Test func soMuchIsTakenAtOnceAndNoMore() async throws {
        func handed(_ name: String, _ size: UInt64) throws -> NSItemProvider {
            let place = root.appending(path: name)
            try Data().write(to: place)
            let file = try FileHandle(forWritingTo: place)
            try file.truncate(atOffset: size)
            try file.close()
            return try #require(NSItemProvider(contentsOf: place))
        }
        let item = NSExtensionItem()
        item.attachments = [try handed("first.bin", 20 << 20), try handed("second.bin", 12 << 20)]
        let taken = try await ShareTaking(folder: sheet).take([item])
        #expect(taken.files == ["first.bin", "second.bin"])
        taken.remove(from: sheet)
        item.attachments = [try handed("first.bin", 20 << 20), try handed("third.bin", 13 << 20)]
        await #expect(throws: ShareTaking.Failure.large("third.bin")) { try await ShareTaking(folder: self.sheet).take([item]) }
        #expect(try FileManager.default.contentsOfDirectory(atPath: sheet.path).isEmpty)
    }

    @MainActor @Test func whatWasSharedStandsInNewWorkWithItsFiles() async throws {
        var intake = SystemIntake(text: "Read this", target: .newWork)
        #expect(intake.makePlace(in: sheet))
        try Data("a,b".utf8).write(to: intake.file(0, in: sheet))
        try Data("c".utf8).write(to: intake.file(1, in: sheet))
        intake.files = ["numbers.csv", "notes.txt"]
        #expect(intake.send(from: sheet, by: group))
        let fleet = Fleet(windows: ProfileWindows()), arrivals = SharedArrivals(folder: app, group: group)
        let draft = fleet.startDraft
        defer { (draft.words, draft.files) = ("", []) }
        await arrivals.look(in: fleet)
        await arrivals.reading?.value
        #expect(draft.words == "Read this" && draft.files.map(\.name) == ["numbers.csv", "notes.txt"])
        #expect(draft.files.map(\.bytes) == [Data("a,b".utf8), Data("c".utf8)])
    }

    @Test func theWidgetsReadWhatTheAppWroteLast() {
        #expect(SystemRoster.read(from: group) == nil)
        var roster = SystemRoster(at: Date(timeIntervalSince1970: 1_000), rows: [.init(id: "1", title: "Fix the page", state: .waiting)])
        #expect(roster.write(to: group) && SystemRoster.read(from: group) == roster)
        roster.rows = []
        #expect(roster.write(to: group) && SystemRoster.read(from: group)?.rows.isEmpty == true && group.all().count == 1)
    }
}
