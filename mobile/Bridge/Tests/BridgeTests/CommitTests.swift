import Foundation
import Testing

@testable import MoonshipBridge

private let token = Data(repeating: 91, count: 32)

private func snapshot(
    paths: [String] = ["Tests/Çark.swift", "notes.md"], flags: UInt32 = 3, receipt: Data = token
) -> Data {
    var reply = Writer()
    reply.tag(1)
    reply.blob(receipt)
    reply.string("release")
    reply.string("9a816db")
    reply.u32(flags)
    reply.u32(UInt32(paths.count))
    for path in paths { reply.string(path) }
    return reply.data
}

@Test func stagedCommitShowsExactPathsAndPinsTheReviewToItsSession() throws {
    let link = UUID()
    let query = try CommitRequest(7, folder: "/café", connection: link)
    var r = Reader(try Request.commit(query).encode())
    let size = try r.u32()
    #expect(r.available == size)
    #expect(try r.u8() == 57)
    #expect(try r.u32() == 7)
    #expect(try r.blob() == GitReview.hash(Data("/café".utf8)))
    #expect(try r.u32() == 0)
    #expect(r.available == 0)
    let review = try query.preview(snapshot())
    #expect(review.branch == "release" && review.head == "9a816db")
    #expect(review.paths == ["Tests/Çark.swift", "notes.md"])
    #expect(review.hooks && review.signing)
    for bad in [
        snapshot(paths: []), snapshot(flags: 4), snapshot(receipt: Data()), snapshot(paths: ["a", "a"]),
        snapshot(paths: [""]), snapshot(paths: ["a/../b"]), snapshot().dropLast(), snapshot() + Data([0]),
    ] {
        #expect(throws: BridgeFailure.malformed) { try query.preview(bad) }
    }
    let names = try query.preview(snapshot(paths: ["café", "cafe\u{301}"]))
    #expect(names.paths.count == 2)
}

@Test func stagedCommitRequiresExactPreviewAndDoesNotReplayLostConfirmation() throws {
    let link = UUID()
    let path = "/café"
    let review = try CommitRequest(7, folder: path, connection: link).preview(snapshot())
    func confirm(_ message: String, terminal: UInt32 = 7, folder: String = path, via connection: UUID = link) throws
        -> CommitRequest
    {
        try review.confirm(message, terminal: terminal, folder: folder, connection: connection)
    }
    #expect(throws: CommitIssue.changed) { try confirm("Other", terminal: 8) }
    #expect(throws: CommitIssue.changed) { try confirm("Other", folder: "/cafe\u{301}") }
    #expect(throws: CommitIssue.changed) { try confirm("Other", via: UUID()) }
    for value in ["", "\t \n", "bad\0message", String(repeating: "ç", count: 4097)] {
        #expect(throws: CommitIssue.message) { try confirm(value) }
    }
    let message = "  Fix navigation 💡\n\nÇözüm"
    let call = try confirm(message)
    var r = Reader(try Request.commit(call).encode())
    _ = try r.u32()
    #expect(try r.u8() == 57)
    #expect(try r.u32() == 7)
    #expect(try r.blob() == GitReview.hash(Data(path.utf8)))
    #expect(try r.u32() == 1)
    #expect(try r.blob() == token)
    #expect(try r.string() == message)
    #expect(r.available == 0)
    var result = Writer()
    result.tag(2)
    result.string("Committed 9a816db")
    #expect(try call.confirmed(result.data) == "Committed 9a816db")
    #expect(throws: CommitIssue.unconfirmed) { try call.confirmed(result.data.dropLast()) }
    #expect(throws: CommitIssue.unconfirmed) { try call.confirmed(snapshot()) }
    for code in 1...5 {
        var error = Writer()
        error.tag(0)
        error.u32(UInt32(code))
        error.string("Host explanation")
        let expected: [CommitIssue] = [.changed, .unavailable("Host explanation"), .message, .unconfirmed, .busy]
        #expect(throws: expected[code - 1]) { try call.confirmed(error.data) }
    }
}
