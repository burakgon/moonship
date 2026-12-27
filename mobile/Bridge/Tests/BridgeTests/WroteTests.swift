import Foundation
import Testing

@testable import MoonshipBridge

/// When a person last wrote in what a computer's list has, and when they last
/// looked at it: told behind all else, since 0.50.
@Suite struct WroteTests {
    // Written by a Core (`layout.rs`, `Sidebar::write`; Android's tests read
    // the same): one of 0.49 with the Helper of a chat, an agent asleep and an
    // update, what one of 0.50 tells behind that, and one that knows of nothing.
    private static let before = bytes(
        "0d0200000000000000030000000000000004000000000000000000000000000000000000000000000000000000000000000000000000000000000000000100000003000000881300000000"
            + "0000c4130000000000000000000001000000010000000300000020000000616261626162616261626162616261626162616261626162616261626162616200000000000000000000000000"
            + "000000000000000000000000000000010000000100000004000000200000006364636463646364636463646364636463646364636463646364636463646364010000000100000003000000"
            + "9213000000000000010000002b0000005b7b226964223a312c2270726f66696c65223a22636f646578222c227374617465223a2272756e73227d5d01000000")
    private static let wrote = bytes(
        "0400000000000000200000006162616261626162616261626162616261626162616261626162616261626162a00f000000000000ba13000000000000010000000100000034000000000000"
            + "0000bf13000000000000020000000b0000002f776f726b2f6f72626974a00f000000000000ba130000000000000200000000000000740e000000000000000000000000000001000000")
    private static let nothing = bytes(
        "0d0200000000000000030000000000000004000000000000000000000000000000000000000000000000000000000000000000000000000000000000000100000003000000881300000000"
            + "0000c4130000000000000000000001000000000000000000000000000000000000000000000000000000000000000000000001000000000000000100000000000000010000000000000001"
            + "0000000000000001000000")

    private static func bytes(_ hex: String) -> Data {
        var (all, rest) = (Data(), hex[...])
        while let byte = UInt8(rest.prefix(2), radix: 16) {
            all.append(byte)
            rest = rest.dropFirst(2)
        }
        return all
    }

    private func read(_ data: Data) throws -> Sidebar {
        guard case .sidebar(let list) = try Reply.decode(data) else { throw BridgeFailure.malformed }
        return list
    }

    @Test func aComputerTellsLastWhenAPersonWroteAndLooked() throws {
        let space = String(repeating: "ab", count: 16)
        let told = try read(Self.before + Self.wrote)
        #expect(
            told.list?.wrote
                == WroteTimes(
                    rows: [
                        .workspace(space): Wrote(wrote: 4000, looked: 5050), .terminal(4): Wrote(wrote: 0, looked: 5055),
                    ],
                    projects: ["/work/orbit": Wrote(wrote: 4000, looked: 5050), "": Wrote(wrote: 3700, looked: 0)]))
        #expect(told.updates.map(\.id) == [1] && told.list?.workspaces == [3: space] && told.awake)
        // That it tells the part says that it knows: of nothing yet, here.
        #expect(try read(Self.nothing).list?.wrote == WroteTimes())
    }

    @Test func oneOfBeforeTellsAllButThatAndSoDoesOneThatIsCutShort() throws {
        let before = try read(Self.before)
        #expect(before.list != nil && before.list?.wrote == nil && before.updates.map(\.id) == [1])
        for end in [5, 12, 40, 90] { #expect(try read(Self.before + Self.wrote.dropLast(end)) == before, "\(end)") }
        // What only a later version tells of is read past.
        var later = Self.wrote
        later[later.startIndex + 4] = 9
        let told = try read(Self.before + later).list?.wrote
        #expect(told?.rows.keys.sorted { $0.word < $1.word } == [.terminal(4)] && told?.projects.count == 2)
    }

    @Test func aWorkspaceSaysWhetherAPersonNamedIt() throws {
        let list = try ProjectCatalog(
            reading: Data(
                #"""
                {"version":1,"agents":[],"workspaces":[
                {"id":"a","root":"/w/orbit","project":"orbit","folder":"/w/a","name":"Login","branch":"","terminals":[],"git":true,"named":true},
                {"id":"b","root":"/w/orbit","project":"orbit","folder":"/w/b","name":"fix the","branch":"","terminals":[],"git":true},
                {"id":"c","root":"/w/orbit","project":"orbit","folder":"/w/c","name":"c","branch":"","terminals":[],"git":true,"named":"yes"}]}
                """#.utf8))
        #expect(list.workspaces.map(\.isNamed) == [true, false, false])
    }
}
