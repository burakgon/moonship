import Foundation
import Testing

@testable import MoonshipBridge

@Test func agentCountersCannotOverflowOrMisreportNegativeCacheSizes() throws {
    func parse(_ contents: String, window: String = "") throws -> AgentUsage {
        try AgentUsage(decoding: Data(#"{"samples":[\#(contents)],"windows":[\#(window)]}"#.utf8))
    }
    let sample = #"{"time":1810000000,"input":32,"cached":8,"output":11}"#
    let valid = try parse(sample)
    #expect(valid.samples.first?.total == 43)
    #expect(try parse("").samples.isEmpty)
    for invalid in ["-1", "0", "7", "9223372036854775807", "false", "null"] {
        #expect(throws: BridgeFailure.malformed) {
            _ = try parse(sample.replacingOccurrences(of: "32", with: invalid))
        }
    }
    #expect(throws: BridgeFailure.malformed) {
        _ = try parse(Array(repeating: sample, count: 13).joined(separator: ","))
    }
    let window = #"{"time":1810000000,"minutes":300,"percent":98.8,"reset":1810001000}"#
    #expect(try parse("", window: window).windows.first?.percent == 98.8)
    for pair in [("1810001000", "-300"), ("300", "0"), ("98.8", "101"), ("98.8", "-0.05"), ("98.8", "1e900")] {
        #expect(throws: BridgeFailure.malformed) {
            _ = try parse("", window: window.replacingOccurrences(of: pair.0, with: pair.1))
        }
    }
    #expect(throws: BridgeFailure.malformed) {
        _ = try parse("", window: Array(repeating: window, count: 3).joined(separator: ","))
    }
}
