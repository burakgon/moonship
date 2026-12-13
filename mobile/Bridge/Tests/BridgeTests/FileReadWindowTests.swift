import Foundation
import Testing

@testable import MoonshipBridge

private func take(_ window: inout FileReadWindow, _ outstanding: Int) throws -> Range<Int> {
    let part = window.next(outstanding: outstanding)
    return try #require(part)
}

@Test(arguments: [0, 1, 32_767, 32_768, 32_769, 262_144, 1_048_579])
func streamsAContiguousPrefixDespiteShortAndUnorderedReads(size: Int) throws {
    // Every response is shorter than a full block. Deliver newer
    // requests first, including the EOF response after the final block.
    let pattern = Data((0..<521).map { UInt8(truncatingIfNeeded: $0 * 37) })
    var source = Data()
    while source.count < size { source.append(pattern) }
    source = Data(source.prefix(size))
    for limit in [size, size + 1_200_000] {
        var window = try FileReadWindow(limit: limit)
        var waiting = [Range<Int>]()
        var actual = Data()
        var replies = 0
        while true {
            while let request = window.next(outstanding: waiting.count) { waiting.append(request) }
            guard !waiting.isEmpty else { break }
            try #require(waiting.count <= 32 && replies < 1024)
            let request = waiting.remove(at: replies.isMultiple(of: 7) ? 0 : waiting.count - 1)
            let count = min(13_001, request.count, max(0, size - request.lowerBound))
            let data = count == 0 ? nil : source.subdata(in: request.lowerBound..<request.lowerBound + count)
            try window.accept(request, bytes: data) { actual.append($0) }
            replies += 1
        }
        try window.verifyComplete()
        #expect(window.received == size)
        let exact = actual == source
        #expect(exact)
    }
}

@Test func rejectsEmptyDataOversizeAndInconsistentEOF() throws {
    var window = try FileReadWindow(limit: 40_000)
    let start = try take(&window, 0)
    let last = try take(&window, 1)
    #expect(throws: BridgeFailure.malformed) { try window.accept(start, bytes: Data()) { _ in } }
    #expect(throws: BridgeFailure.overflow) {
        try window.accept(last, bytes: Data(repeating: 1, count: last.count)) { _ in }
    }
    try window.accept(last, bytes: Data([1])) { _ in Issue.record("Out-of-order bytes reached the file") }
    #expect(throws: BridgeFailure.self) { try window.accept(start, bytes: nil) { _ in } }
    #expect(throws: BridgeFailure.self) { try window.verifyComplete() }
}

@Test func aStalledFirstReadBoundsOutOfOrderMemory() throws {
    var window = try FileReadWindow(limit: Int.max - 1)
    let payload = Data(repeating: 7, count: TransferWindow.block)
    for _ in 0..<8 {
        let request = try take(&window, 0)
        try window.accept(request, bytes: payload) { _ in }
    }
    let stalled = try take(&window, 0)
    for _ in 1..<32 {
        let request = try take(&window, 1)
        try window.accept(request, bytes: payload) { _ in Issue.record("Gap in download") }
    }
    let full = window.next(outstanding: 1)
    #expect(full == nil)
    var drained = 0
    try window.accept(stalled, bytes: payload) { drained += $0.count }
    #expect(drained == 1 << 20)
    let next = try take(&window, 0)
    #expect(next.lowerBound == 40 * 32_768)
}
