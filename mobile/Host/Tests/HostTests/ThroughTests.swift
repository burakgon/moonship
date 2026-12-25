import CryptoKit
import Darwin
import Foundation
import MoonshipLink
import Testing

@testable import MoonshipHost

/// What a phone asks this Mac about the other computers, and the ways it has
/// to them, with a program of the test's own in the place of Moonship's.
@Suite(.serialized)
struct ThroughTests {
    /// Serves both kinds of streams with `script`, which has read what the
    /// phone said first as `$said`.
    private func serve(_ script: String, _ fixture: Fixture) async throws -> (LinkListener, UInt16) {
        let program = fixture.store.home.appending(path: "moonship")
        let words =
            "$| = 1; sub take { my ($n, $all) = ($_[0], ''); while (length $all < $n) { sysread(STDIN, $all, $n - length $all, length $all) or exit 3 } $all } "
            + "sub message { print pack('N', length $_[0]), $_[0] } "
            + "open(my $pid, '>', 'pid.new'); print $pid $$; close $pid; rename 'pid.new', 'pid'; "
            + "my $said = take(unpack('N', take(4))); "
        try Data("#!/usr/bin/perl\n\(words)\(script)\n".utf8).write(to: program)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: program.path)
        let relay = TerminalRelay(
            executable: program, environment: ["PATH": "/usr/bin:/bin"], directory: fixture.store.home)
        let listener = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { channel, stream, pin in
            switch channel {
            case .network: try await relay.serving(pin).network(stream)
            case .through: try await relay.serving(pin).through(stream)
            default: throw LinkFailure.invalid
            }
        }
        return (listener, try await listener.start())
    }

    private func way(_ fixture: Fixture, _ port: UInt16, _ purpose: ThroughRequest.Purpose = .files) async throws
        -> DirectStream
    {
        try await DirectStream.dial(
            "127.0.0.1", ticket: fixture.ticket, channel: .through, port: port,
            opening: LinkMessage.encode(ThroughRequest("studio", purpose)), timeout: .seconds(5))
    }

    /// What the program left in its folder, waited for.
    private func left(_ name: String, by fixture: Fixture) async throws -> String {
        for _ in 0..<500 {
            if let text = try? String(contentsOf: fixture.store.home.appending(path: name), encoding: .utf8) {
                return text
            }
            try await Task.sleep(for: .milliseconds(20))
        }
        throw LinkFailure.timeout
    }

    private func ends(_ process: pid_t) async throws -> Bool {
        for _ in 0..<250 {
            if kill(process, 0) != 0 { return true }
            try await Task.sleep(for: .milliseconds(20))
        }
        return false
    }

    @Test func theCommandReadsWhatThePhoneSaysAndIsToldWhichPhoneItIs() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let script = """
            message("{\\"asked\\":\\"@ARGV\\",\\"pin\\":\\"$ENV{MOONSHIP_PHONE_PIN}\\",\\"said\\":$said}");
            sysread(STDIN, my $more, 1); open(my $file, '>', 'done.new'); print $file 'ended by itself'; close $file; rename 'done.new', 'done';
            """
        let (listener, port) = try await serve(script, fixture)
        defer { listener.stop() }
        struct Answer: Decodable, Sendable {
            let asked, pin: String
            let said: [String: Int]
        }
        let stream = try await DirectStream.dial("127.0.0.1", ticket: fixture.ticket, channel: .network, port: port)
        try await stream.send(LinkMessage.encode(["network": 1]))
        let answer = try await stream.limited(to: .seconds(5)) { try await stream.message(Answer.self) }
        #expect(answer.asked == "network phone" && answer.said == ["network": 1])
        #expect(answer.pin == SHA256.hash(data: fixture.grant.certificate).map { String(format: "%02x", $0) }.joined())
        // It has more to do once the phone has read that, as where a phone
        // leaves: it is told of that by the end, and not stopped.
        #expect(!FileManager.default.fileExists(atPath: fixture.store.home.appending(path: "done").path))
        stream.close()
        #expect(try await left("done", by: fixture) == "ended by itself")
    }

    @Test func aWayHandsOnEveryByteBothWaysAndTheLastOnesToo() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        // It says back what it hears, and once that ends a good deal more.
        // What the phone wants stands in no order.
        let script = """
            die unless "@ARGV" eq 'bridge through' && $said =~ /"computer":"studio"/ && $said =~ /"what":"files"/;
            print '1'; while (sysread(STDIN, my $heard, 65536)) { print $heard } print 'x' x 3_000_000;
            """
        let (listener, port) = try await serve(script, fixture)
        defer { listener.stop() }
        let stream = try await way(fixture, port)
        defer { stream.close() }
        let bytes = Data((0..<1_048_577).map { UInt8(truncatingIfNeeded: $0 &* 31) })
        async let sent: Void = stream.send(bytes)
        #expect(try await stream.limited(to: .seconds(20)) { try await stream.read(count: bytes.count) } == bytes)
        try await sent
        // The phone says no more, and reads on.
        try await stream.finish()
        var last = 0
        while let packet = try? await stream.receive() { last += packet.count }
        #expect(last == 3_000_000)
        let pid = try #require(pid_t(try await left("pid", by: fixture)))
        #expect(try await ends(pid))
    }

    @Test func aPhoneThatIsLetInNoMoreIsOffEveryWayWithinASecond() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let (listener, port) = try await serve("print '1on'; sleep 60;", fixture)
        defer { listener.stop() }
        let stream = try await way(fixture, port, .web(5173))
        defer { stream.close() }
        #expect(try await stream.read(count: 2) == Data("on".utf8))
        let pid = try #require(pid_t(try await left("pid", by: fixture)))
        listener.revalidate()
        #expect(stream.active && kill(pid, 0) == 0)
        try fixture.store.revoke(SHA256.hash(data: fixture.grant.certificate).withUnsafeBytes { Data($0) })
        listener.revalidate()
        await #expect(throws: (any Error).self) { try await stream.limited(to: .seconds(5)) { try await stream.receive() } }
        #expect(try await ends(pid))
    }

    /// The App lets each phone ask, and leaves what it reaches to the record
    /// that Moonship keeps of it; a Mac that shares nothing answers nothing.
    @Test func everyPhoneMayAskWhereDirectIsOn() {
        var settings = HostStore.Settings(addresses: ["local"], port: 47761, advertise: false)
        #expect(settings.allows(.network) && settings.allows(.through) && !settings.allows(.video))
        settings.enabled = false
        #expect(!settings.allows(.network) && !settings.allows(.through))
    }
}
