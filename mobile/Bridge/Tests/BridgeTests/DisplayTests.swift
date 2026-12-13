import Foundation
import Testing

@testable import MoonshipBridge

@Test func onlyAStandaloneLitPrimaryCanOmitActivity() throws {
    let tablet = RemoteSimulator(id: UUID(), name: "Tablet", runtime: "iOS", hasHinge: false, deviceType: "iPad")
    let duo = RemoteSimulator(id: UUID(), name: "Duo", runtime: "iOS", hasHinge: true, deviceType: "iPhone-Duo")
    let panel = #"{"displayId":1,"name":"LCD","primary":true,"backlightState":"activeOn"}"#
    let off = panel.replacingOccurrences(of: "activeOn", with: "off")
    let inactive = panel.replacingOccurrences(of: "}", with: #","active":false}"#)
    let secondary = #"{"displayId":3,"name":"LCD","primary":false,"active":true}"#
    func reports(_ list: [String]) -> Data {
        Data(#"{"result":{"displays":[\#(list.joined(separator:","))]}}"#.utf8)
    }
    #expect(try tablet.decodeDisplays(reports([panel])).first?.active == true)
    #expect(try tablet.decodeDisplays(reports([off])).first?.active == false)
    #expect(try tablet.decodeDisplays(reports([inactive])).first?.active == false)
    #expect(try duo.decodeDisplays(reports([panel])).first?.active == false)
    for device in [tablet, duo] {
        #expect(try device.decodeDisplays(reports([panel, secondary])).filter(\.active).map(\.id) == [3])
        #expect(throws: BridgeFailure.malformed) { _ = try device.decodeDisplays(reports([panel, panel])) }
    }
}
