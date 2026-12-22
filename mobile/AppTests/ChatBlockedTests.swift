import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What stands over the field while the agent cannot go on, and what it offers.
@MainActor @Suite(.serialized) struct ChatBlockedTests {
    /// What Claude offers to allow from now on is said whole in the phone's
    /// language, and what it is for stays as Claude has it.
    @Test(arguments: [
        ("Allow Edits for This Chat", "Bu Sohbette Düzenlemelere İzin Ver"),
        ("Allow changes in ../notes in this chat", "Bu sohbette ../notes içinde değişikliğe izin ver"),
        (
            "Always allow cargo bench and changes in ../notes in this chat",
            "Bu sohbette cargo bench için ve ../notes içinde değişikliğe hep izin ver"
        ),
        ("Always allow fetching from docs.rs in this chat", "Bu sohbette docs.rs adresinden getirmeye hep izin ver"),
        ("Always allow reading etc/hosts in this chat", "Bu sohbette etc/hosts okumaya hep izin ver"),
    ])
    func whatIsAllowedFromNowOnIsSaidInTurkish(_ english: String, _ turkish: String) throws {
        let table = try #require(
            Bundle.main.path(forResource: "Engine", ofType: "strings", inDirectory: nil, forLocalization: "tr"))
        let words = ChatWords(try #require(NSDictionary(contentsOfFile: table) as? [String: String]))
        #expect(words.local(english) == turkish)
    }
}
