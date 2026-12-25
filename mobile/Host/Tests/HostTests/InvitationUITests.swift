#if DEBUG
    import Foundation
    import MoonshipLink
    import Testing

    @testable import MoonshipHost

    @MainActor @Suite(.serialized)
    struct InvitationUITests {
        /// The simulator gets the code as Moonship's window gets it to draw,
        /// and nothing else. The digits that its phone shows must be those of
        /// the window before the test can grant any access.
        @Test(.enabled(if: ProcessInfo.processInfo.environment["MS_TEST_INVITATION"] == "1"))
        func pairSimulatedPhone() async throws {
            let root = try #require(HostStore.fixtureDirectory)
            let store = HostStore.standard
            let settings = try store.settings()
            try #require(
                settings.addresses == ["127.0.0.1"] && store.home.deletingLastPathComponent().path == root.path)
            try #require(try store.members().isEmpty)
            let installation = try Data(contentsOf: root.appending(path: "config/device-id"))
            try #require(installation.count == 16)
            let loopback = "127.0.0.1"
            let console = HostConsole(
                preview: store, interfaces: [HostInterface(name: "Studio", address: loopback, loopback: false)],
                bound: [loopback], installation: installation)
            defer { console.endPairing() }
            let window = DirectInterface(console)
            let deadline = ContinuousClock.now + .seconds(110)
            func comes(_ stage: JoiningReply.Stage) async throws -> JoiningReply {
                while ContinuousClock.now < deadline {
                    let reply = window.joining()
                    if reply.stage == stage { return reply }
                    try await Task.sleep(for: .milliseconds(20))
                }
                throw LinkFailure.timeout
            }
            _ = window.answer(Data(#"{"do":"begin"}"#.utf8))
            let code = try #require(try await comes(.shows).code)
            try Data(code.utf8).write(to: root.appending(path: "invite.json"), options: .atomic)
            let digits = try #require(try await comes(.compares).digits)
            let answer = root.appending(path: "phone-code")
            while !FileManager.default.fileExists(atPath: answer.path), ContinuousClock.now < deadline {
                try await Task.sleep(for: .milliseconds(80))
            }
            let shown = try String(contentsOf: answer, encoding: .utf8)
            try #require(shown == digits && shown.count == 6)
            _ = window.answer(Data(#"{"do":"answer","digits":"\#(shown)","yes":true}"#.utf8))
            _ = try await comes(.done)
            try #require(try store.members().count == 1)
        }
    }
#endif
