import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// The page of a server's sign-in on this phone, and where it comes back to.
@Suite struct ChatSignInTests {
    private func sign(_ answer: [String: Any]) -> ChatSignIn? { ChatSignIn(ChatValue(answer).object ?? [:], to: "tickets") }

    @Test func onlyAPageOfTheWebIsOpened() {
        #expect(sign(["url": "https://example.com/authorize?a=1"])?.url.host() == "example.com")
        for url in ["", "file:///etc/hosts", "javascript:alert(1)", "example.com", "https:"] { #expect(sign(["url": url]) == nil, "\(url)") }
        #expect(sign([:]) == nil && sign(["url": "https://example.com"])?.finishes == false)
        #expect(sign(["url": "https://example.com", "finish": true])?.finishes == true)
    }

    @Test func theAddressItComesBackToIsHandedOverAndNoOther() throws {
        let one = try #require(sign(["url": "https://example.com/authorize", "returns": "http://127.0.0.1:41234/callback"]))
        #expect(one.finishes)
        for back in ["", "?code=1&state=2", "#code=1", "/more"] { #expect(one.isBack("http://127.0.0.1:41234/callback" + back)) }
        for other in ["http://127.0.0.1:41234/callbacks?code=1", "http://127.0.0.1:4123/callback", "https://example.com/?to=http://127.0.0.1:41234/callback"] {
            #expect(!one.isBack(other), "\(other)")
        }
        let whole = try #require(sign(["url": "https://example.com", "returns": "http://localhost:9/"]))
        #expect(whole.isBack("http://localhost:9/any?code=1") && !whole.isBack("http://localhost:91/"))
    }
}
