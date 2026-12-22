import Foundation
import Testing

@testable import MoonshipBridge

@Test func recognizesSessionListsAndStableTabIDs() throws {
    let sessions = Data(#"{"sessions":[{"name":"studio"},{"session":"dev"},"studio",""]}"#.utf8)
    #expect(try Multiplexer.herdr.sessions(from: sessions) == ["dev", "studio"])
    let response = Data(
        #"{"result":{"tabs":[{"tab_id":"w10:t21","label":"Stüdyo: web","number":3,"focused":true}]}}"#.utf8)
    let tabs = try Multiplexer.herdr.tabs(from: response)
    let active = try #require(tabs.first)
    #expect(active.id == "w10:t21" && active.index == 3 && active.active)
    #expect(active.title == "Stüdyo: web")
    let focus = try Multiplexer.herdr.select(active, in: "studio")
    #expect(focus.contains("w10:t21") && !focus.contains(active.title))
    #expect(try Multiplexer.herdr.select(nil, in: "studio").contains("create --focus"))
    #expect(throws: BridgeFailure.malformed) { try Multiplexer.tmux.select(active, in: "studio") }
    let tmux = try Multiplexer.tmux.tabs(from: Data("@4:0:1:Logs: today\n".utf8))
    #expect(tmux.first?.title == "Logs: today")
    #expect(throws: BridgeFailure.malformed) { try Multiplexer.herdr.select(tmux.first, in: "studio") }
}

@Test func refusesStaleOrAmbiguousTabIDs() {
    for value in ["", "w1", "1:2", "w1:t", "w1:t1\n", "w1 t2", "w2:t3:t7"] {
        let row = ["label": "Demo", "tab_id": value, "focused": true, "number": 1] as [String: Any]
        let data = try? JSONSerialization.data(withJSONObject: ["result": ["tabs": [row]]])
        #expect(throws: BridgeFailure.malformed) { try Multiplexer.herdr.tabs(from: data ?? Data()) }
    }
    let invalid = Data(#"[{"name":"A","position":9223372036854775807}]"#.utf8)
    #expect(throws: BridgeFailure.malformed) { try Multiplexer.zellij.tabs(from: invalid) }
    let duplicate = Data("@2:1:0:Editor\n@2:2:1:Logs\n".utf8)
    #expect(throws: BridgeFailure.malformed) { try Multiplexer.tmux.tabs(from: duplicate) }
}

/// Without the program there is nothing to list, and the computer says why in
/// words: a person read that a command ended with 127.
@Test func aComputerWithoutTheProgramSaysThatItIsNotInstalled() {
    for program in Multiplexer.allCases {
        #expect(program.list.contains("command -v \(program.rawValue) >/dev/null || "))
        #expect(program.list.contains(String(localized: "\(program.title) is not installed on the computer.")))
    }
}
