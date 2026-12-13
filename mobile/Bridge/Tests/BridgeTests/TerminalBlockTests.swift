import Foundation
import Testing

@testable import MoonshipLink

@Test func terminalBlocksRoundTripOneReadAtATime() throws {
    let short = Data("ping".utf8)
    let largest = Data(repeating: 0x13, count: TerminalBlock.maximum)
    let ansi = Data(String(repeating: "\u{1B}[31mDönüş 漢字✓\u{1B}[0m\n", count: 230).utf8)
    let random = Data((0..<4096).map { _ in UInt8.random(in: 0...255) })
    for data in [short, largest, ansi, random, largest.dropFirst(5)] {
        let encoded = try TerminalBlock.encode(data)
        let block = try TerminalBlock(header: encoded.prefix(TerminalBlock.headerSize))
        #expect(block.plain == data.count)
        #expect(block.wire <= block.plain)
        if data == short { #expect(block.plain == block.wire) }
        if data == largest || data == ansi { #expect(block.wire < data.count / 4) }
        let payload = encoded.dropFirst(TerminalBlock.headerSize)
        #expect(try block.decode(payload) == data)
        #expect(throws: LinkFailure.invalid) { _ = try block.decode(payload.dropLast()) }
    }
}

@Test func terminalBlocksRejectOversizedOrInconsistentFrames() throws {
    #expect(throws: LinkFailure.overflow) { _ = try TerminalBlock.encode(Data()) }
    #expect(throws: LinkFailure.overflow) {
        _ = try TerminalBlock.encode(Data(repeating: 0x58, count: TerminalBlock.maximum + 1))
    }
    for header: [UInt8] in [
        [], [0, 0, 0, 0, 0, 0, 0, 0], [0, 0, 0, 9, 0, 0, 0, 10],
        [0, 0, 128, 1, 0, 0, 0, 1], [0, 0, 1, 1, 0, 0, 0, 0],
    ] {
        #expect(throws: LinkFailure.self) { _ = try TerminalBlock(header: Data(header)) }
    }
    let encoded = try TerminalBlock.encode(Data(repeating: 65, count: 2048))
    let payload = encoded.dropFirst(TerminalBlock.headerSize)
    for size: UInt8 in [4, 9] {
        var header = Data(encoded.prefix(TerminalBlock.headerSize))
        header[2] = size
        let block = try TerminalBlock(header: header)
        #expect(throws: LinkFailure.invalid) { _ = try block.decode(payload) }
    }
}
