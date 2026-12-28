import Foundation
import Testing

@testable import MoonshipBridge

/// Which pasted lines are keys and which are not. No key here is one: each is made of a row of letters
/// that goes round.
///
/// T3 Code's cases (`packages/client-runtime/src/secretRequest.test.ts`), under the MIT License (see
/// LICENSE-T3CODE), and some more: the computer's own list has them all (`chat/secrets/forms_cases.rs`).
struct KnownKeysTests {
    private func hex(_ n: Int) -> String { String(String(repeating: "0123456789abcdef", count: 8).prefix(n)) }
    private func word(_ n: Int) -> String {
        String(String(repeating: "aB3dEF5gH7jK9mN1pQ2rS4tU6vW8xY0zA", count: 8).prefix(n))
    }
    private func name(_ line: String) -> String? { KnownKeys.key(in: line)?.name }

    @Test func eachFormIsKnownByItsWholeLength() {
        let openAI = "sk-proj-" + word(74) + "T3BlbkFJ" + word(58)
        let forms: [(String, String)] = [
            ("sk-or-v1-" + hex(64), "OPENROUTER_API_KEY"), ("sk-ant-api03-" + word(93) + "AA", "ANTHROPIC_API_KEY"),
            (openAI, "OPENAI_API_KEY"), ("ghp_" + word(36), "GITHUB_TOKEN"),
            ("github_pat_" + word(22) + "_" + word(59), "GITHUB_TOKEN"), ("AIza" + word(35), "GOOGLE_API_KEY"),
            ("npm_" + word(36), "NPM_TOKEN"), ("SG." + word(22) + "." + word(43), "SENDGRID_API_KEY"),
            ("hf_" + String(String(repeating: "aBCdefGH", count: 5).prefix(34)), "HF_TOKEN"),
        ]
        for (whole, called) in forms {
            #expect(name(whole) == called)
            #expect(name(String(whole.dropLast())) == nil, "\(called) without its last")
            #expect(name(whole + "b") == nil, "\(called) and one more")
        }
        for (n, known) in [(23, false), (24, true), (64, true), (65, false)] {
            #expect((name("xoxb-123456-1234567-" + word(n)) == "SLACK_TOKEN") == known)
        }
    }

    @Test func aLineThatGivesANameIsReadAsAShellDoes() {
        let of = "npm_" + word(36)
        for line in ["export TOKEN=\(of)", "  export\tTOKEN = '\(of)'  # of the robot", "TOKEN=\(of)#not said", "TOKEN=\"\(of)\"\n"] {
            #expect(KnownKeys.key(in: line) == .init(name: "TOKEN", value: of), "\(line)")
        }
        for line in ["TOKEN=\"\(of)'", "TOKEN=\(of) more", "9TOKEN=\(of)", "MY-TOKEN=\(of)", "TOKEN: \(of)"] {
            #expect(name(line) == nil, "\(line)")
        }
        // What a build tool publishes is no secret.
        #expect(name("NEXT_PUBLIC_MAPS=" + "AIza" + word(35)) == nil && name("vite_a=" + "AIza" + word(35)) == nil)
        #expect(name("MY_VITE_KEY=" + "AIza" + word(35)) == "MY_VITE_KEY")
    }

    @Test func proseHashesLinksAndNamesAreLeftAlone() {
        for text in [
            "a7f3c9e1b2d4f6a8c0e2b4d6f8a0c2e4b6d8f0a2", "https://openrouter.ai/keys", "Here is my key: sk-or-v1-" + hex(64),
            "sk-proj-My-Project-2024-backend-service-deployment-config", "ghp_" + String(repeating: "a", count: 36),
            "API_KEY=" + hex(40), word(48), "", "Şu an kaç testin geçtiğini söyler misin?", "npm_" + word(35) + "é",
            "npm_" + word(36) + "\nnpm_" + word(36),
        ] {
            #expect(name(text) == nil, "\(text)")
        }
    }

    @Test func oneThatWasFoundIsToldWithoutItself() {
        let of = "npm_" + word(36), found = KnownKeys.key(in: of)
        #expect(found.map { "\($0)" } == "NPM_TOKEN, 40 letters")
        var told = ""
        dump(found, to: &told)
        #expect(!told.contains(of) && !String(reflecting: found).contains(of))
    }
}
