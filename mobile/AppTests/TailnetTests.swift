import Foundation
import Testing

@testable import Moonship

/// This phone's own way into a Tailscale network.
@MainActor struct TailnetTests {
    /// Without the internet the address of the page that signs in never comes:
    /// then the button is there again, with why.
    @Test func aSignInWhosePageNeverComesEndsAndSaysWhy() async throws {
        let tailnet = PhoneTailnet()
        tailnet.expectPage(for: .milliseconds(50))
        #expect(tailnet.signingIn && tailnet.trouble == nil)
        _ = try await comes { !tailnet.signingIn }
        #expect(!tailnet.signingIn)
        #expect(tailnet.trouble == String(localized: "Tailscale could not be reached."))
        // Pressed once more it waits again, and says nothing of before.
        tailnet.expectPage(for: .seconds(30))
        #expect(tailnet.signingIn)
        tailnet.giveUp()
        #expect(!tailnet.signingIn)
    }
}
