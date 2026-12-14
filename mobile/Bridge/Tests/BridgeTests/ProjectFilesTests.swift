import Foundation
import Testing

@testable import MoonshipBridge

private let hello = Data("MOONBR01".utf8) + Data(0..<28)
private let key = Data(repeating: 7, count: 32)
private let revision = Data(repeating: 9, count: 32)

private func listing(_ paths: [String], git: UInt32 = 1, key: Data = key) -> Data {
    var w = Writer()
    w.tag(1)
    w.string("/project")
    w.blob(key)
    w.u32(git)
    w.u32(UInt32(paths.count))
    for path in paths { w.string(path) }
    return w.data
}

private func document(_ path: String, _ text: String, flags: UInt32 = 3) -> Data {
    var w = Writer()
    w.tag(2)
    w.string(path)
    w.blob(revision)
    w.u32(flags)
    w.string(text)
    return w.data
}

@Test func fileNamesUseExactBytesAndNeverEscapeTheCatalog() async throws {
    let call = try ProjectFileRequest(5, folder: "/project", greeting: Greeting(hello))
    let paths = [".github/code", "a/one.swift", "cafe\u{301}", "café", "🪐"]
    let files = try await call.list(listing(paths))
    #expect(files.paths == paths && files.git && files.key == key)
    #expect(paths.allSatisfy(files.contains))
    #expect(!files.contains("a/one.swift/.."))
    let one = try await call.list(listing(["café"]))
    #expect(!one.contains("cafe\u{301}"))
    let bad = [
        "/absolute", "./x", "a/", "a//b", "a/..", "\u{202E}file", "line\nbreak", ".env",
        ".git/config", "x/\u{301}.hidden/../x", "a/.\u{301}", String(repeating: "a", count: 4097),
    ]
    for path in bad {
        await #expect(throws: BridgeFailure.malformed) { try await call.list(listing([path])) }
    }
    for bytes in [
        listing(["a/b"], git: 0), listing([".gitignore"], git: 0), listing(["z", "b"]),
        listing(["a", "a"]), listing(["a"], git: 2), listing([], key: Data()),
        listing([]) + Data([1]), listing(["one"]).dropLast(),
    ] {
        await #expect(throws: BridgeFailure.malformed) { try await call.list(bytes) }
    }
}

@Test func saveIncludesBothRevisionsAndVerifiesTheExactDocument() async throws {
    var call = try ProjectFileRequest(17, folder: "/project", greeting: Greeting(hello))
    let files = try await call.list(listing(["café"]))
    call.source = (files.key, "café")
    call.update = (revision, "Hi\t🚀\né")
    let data = try Request.document(call).encode()
    var r = Reader(data)
    #expect(try r.u32() == UInt32(data.count - 4))
    #expect(try r.u8() == 47)
    #expect(try r.u32() == 17)
    #expect(try r.blob() == GitReview.hash(Data("/project".utf8)))
    #expect(try r.u32() == 2)
    #expect(try r.blob() == key)
    #expect(try r.string() == "café")
    #expect(try r.blob() == revision)
    #expect(try r.string() == "Hi\t🚀\né")
    #expect(r.available == 0)
    let ok = document("café", "Hi\t🚀\né")
    let file = try await call.document(ok)
    #expect(file.call.update == nil)
    #expect(file.crlf && file.editable && file.revision == revision)
    for bad in [
        document("cafe\u{301}", file.text), document(file.path, "Hi\t🚀\ne\u{301}"),
        document(file.path, file.text, flags: 4), ok + Data([1]), Data([0, 5, 0, 0, 0, 0]),
    ] {
        await #expect(throws: BridgeFailure.malformed) { try await call.document(bad) }
    }
    await #expect(throws: ProjectFileIssue.conflict) {
        try await call.document(Data([0, 5, 0, 0, 0]))
    }
    for bad in ["\r", "\u{0}", "x\u{9b}", String(repeating: "😁", count: 131_073)] {
        call.update = (revision, bad)
        #expect(throws: ProjectFileIssue.self) { try Request.document(call).encode() }
    }
}

@Test @MainActor func oversizedProjectRepliesDoNotWaitForTheBodyOrDisconnectTheTerminal() throws {
    let b = Bridge(send: { _ in }, stop: {})
    try b.receive(hello + Packet.make(6, 1))
    defer { b.close() }
    var screens = 0
    let id = try b.subscribe(.attach(7)) { result in
        if case .success = result { screens += 1 }
    }
    let call = try ProjectFileRequest(7, folder: "/project", greeting: Greeting(hello))
    let work = try WorkspaceRequest(7, folder: "/project", greeting: Greeting(hello))
    let git = try GitReview(7, folder: "/project", greeting: Greeting(hello))
    let raw = Data([8, 24, 0, 80, 0] + [UInt8](repeating: 0, count: 8))
    let screen = Packet.make(2, id, Data(little: UInt32(raw.count)) + raw)
    var checks = 0
    for request in [Request.document(call), .workspace(work), .review(git)] {
        for size: UInt32 in [0, (9 << 20) + 1, .max] {
            var received: BridgeFailure?
            let stream = try b.subscribe(request, single: true) { result in
                if case .failure(let error) = result { received = error as? BridgeFailure }
            }
            let length = Data(little: size)
            try b.receive(Packet.make(2, stream, length.prefix(3)))
            #expect(received == nil)
            try b.receive(Packet.make(2, stream, length.suffix(1)) + screen)
            checks += 1
            #expect(received == (size == 0 ? .malformed : .overflow))
            #expect(b.ready && screens == checks)
        }
    }
}
