import Foundation
import Testing

@testable import MoonshipBridge

@Test func desktopControlsCarryTheStateShownAtConfirmation() throws {
    func node(_ fields: String) throws -> ChromiumNode {
        let json = #"{"role":"checkbox","name":"Archive","\#(fields)}"#
        return try JSONDecoder().decode(ChromiumNode.self, from: Data(json.utf8))
    }
    let original = try node(#"id":"@3","checked":"mixed""#)
    #expect(original.actionable && original.checked == .mixed)
    #expect(try ChromiumAction.click(original).arguments == ["click", "@3"])
    let changed = try node(#"id":"@3","checked":true"#)
    #expect(original != changed)
    #expect(try changed == node(#"id":"@3","checked":"true""#))
    #expect(try changed == node(#"id":"@3","checked":1"#))
    let disabled = try node(#"id":"@3","disabled":true"#)
    #expect(!disabled.actionable)
    #expect(throws: BridgeFailure.malformed) { _ = try ChromiumAction.click(disabled).arguments }
    for invalid in ["button", "@", "@0", "@+1", "@01", "@2147483648", "@２", "@3 "] {
        let bad = try node(#"id":"\#(invalid)""#)
        #expect(!bad.actionable)
        #expect(throws: BridgeFailure.malformed) { _ = try ChromiumAction.click(bad).arguments }
    }
}

@Test func onlyNamedEditableDesktopFieldsAcceptOneBoundedValue() throws {
    func node(_ attributes: String) throws -> ChromiumNode {
        let json = #"{"id":"@28",\#(attributes)}"#
        return try JSONDecoder().decode(ChromiumNode.self, from: Data(json.utf8))
    }
    let search = try node(#""role":"searchbox","name":"Site search""#)
    let option = try node(#""role":"combobox","name":"City""#)
    let quoted = #"Kıyı • "1" / 🚀"#
    #expect(try ChromiumAction.replace(search, quoted).arguments == ["fill", "@28", quoted])
    #expect(try ChromiumAction.replace(option, "istanbul").arguments == ["select", "@28", "istanbul"])
    #expect(!search.actionable && search.accepts("") && !option.accepts(""))
    #expect(search.accepts(String(repeating: "ü", count: 1024)))
    for value in [
        "ok\nsubmit", "a\u{0}b", "\r", "\t", "\u{7f}", "\u{85}", "\u{2028}", String(repeating: "ü", count: 1025),
    ] {
        #expect(throws: BridgeFailure.malformed) { _ = try ChromiumAction.replace(search, value).arguments }
    }
    for attributes in [
        #""role":"textbox","name":"Title","readonly":true"#,
        #""role":"textbox","name":"Title","disabled":"true""#,
        #""role":"button","name":"Save""#,
        #""role":"textbox","name":"  ""#,
    ] {
        let item = try node(attributes)
        #expect(item.field == nil)
        #expect(throws: BridgeFailure.malformed) { _ = try ChromiumAction.replace(item, "hello").arguments }
    }
    #expect(throws: BridgeFailure.malformed) { _ = try ChromiumAction.hover(search).arguments }
}
