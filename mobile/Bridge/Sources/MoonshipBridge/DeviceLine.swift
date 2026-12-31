import Foundation
import MoonshipLink
import Synchronization

/// How the devices of a computer are reached: by a stream of their own on the
/// way that leads to the computer now, so that their pictures never hold up a
/// Terminal.
public enum DeviceWay: Sendable {
    case itself(Passage)
    case through(ThroughComputer)

    fileprivate func pipe() async throws -> any FilePipe {
        switch self {
        case .itself(.direct(let host, let ticket)):
            return stays(try await DirectStream.dial(host, ticket: ticket, channel: .devices, timeout: .seconds(4)))
        case .itself(.ssh(let session)): return try await session.open(.execute(DesktopTool.devices.command))
        case .through(let computer):
            switch computer.passage {
            case .direct: return stays(try await computer.dial(.devices))
            case .ssh(let session): return try await session.open(.execute(computer.command(.devices)))
            }
        }
    }

    private func stays(_ stream: DirectStream) -> any FilePipe {
        stream.stayActive()
        return DirectFilePipe(stream) {}
    }
}

/// Takes what comes over the line apart: after the words it begins with, each
/// time a length of four bytes, one byte for what it is, and that.
struct DeviceReader {
    /// What stands before all else: an account's shell may say something of
    /// its own first (`crates/moonship/src/devices/mod.rs`).
    static let begins = Data("MOONDV01".utf8)
    /// The most that one of them holds: a picture of a device, whole, as text.
    private static let longest = 24 << 20

    private var held = Data()
    private(set) var begun = false

    mutating func take(_ bytes: Data) throws -> [DeviceLine.Said] {
        held.append(bytes)
        if !begun {
            guard let words = held.range(of: Self.begins) else {
                guard held.count < 64 << 10 else { throw LinkFailure.invalid }
                return []
            }
            held = Data(held[words.upperBound...])
            begun = true
        }
        var said = [DeviceLine.Said]()
        var at = held.startIndex
        while held.endIndex - at >= 5 {
            let size = held[at..<(at + 4)].reduce(0) { $0 << 8 | Int($1) }
            guard size <= Self.longest else { throw LinkFailure.overflow }
            guard held.endIndex - at >= 5 + size else { break }
            let body = held.subdata(in: (at + 5)..<(at + 5 + size))
            // What a later Moonship says besides is passed over.
            switch held[at + 4] {
            case 1: said.append(.told(ChatValue(try JSONSerialization.jsonObject(with: body))))
            case 2 where size > 8:
                let watch = body.prefix(4).reduce(0) { $0 << 8 | UInt32($1) }
                said.append(.picture(watch, try VideoFrame.decode(body.subdata(in: 8..<size))))
            default: break
            }
            at += 5 + size
        }
        if at > held.startIndex { held = held.subdata(in: at..<held.endIndex) }
        return said
    }

    static func frame(_ told: [String: ChatValue]) throws -> Data {
        let body = try JSONEncoder().encode(ChatValue.object(told))
        return Swift.withUnsafeBytes(of: UInt32(body.count).bigEndian) { Data($0) } + [1] + body
    }
}

/// The line to the simulators and emulators of a computer. Whatever is said is
/// said in order, by any thread; what comes is read by one.
public final class DeviceLine: Sendable {
    public enum Said: Sendable, Equatable {
        case told(ChatValue)
        /// The next picture of one watch.
        case picture(UInt32, VideoFrame)
        /// How long the way there and back took just now.
        case trip(Duration)
    }

    private struct Out {
        var waiting = Data()
        var sends = false
        var ended = false
    }
    private struct Pulse {
        var heard = ContinuousClock.now
        var asked: ContinuousClock.Instant?
    }

    private let pipe: any FilePipe
    private let reader: Mutex<DeviceReader>
    private let early: Mutex<[Said]>
    private let out = Mutex(Out())
    private let pulse = Mutex(Pulse())
    private let beats = Mutex<Task<Void, Never>?>(nil)

    /// How long a computer has to say something: it answers at once.
    private static let patience = Duration.seconds(5)

    private init(_ pipe: any FilePipe, _ reader: DeviceReader, _ early: [Said]) {
        self.pipe = pipe
        self.reader = Mutex(reader)
        self.early = Mutex(early)
    }

    deinit { close() }

    /// Comes to the devices. Where they are not to be had, `WayRefused` has
    /// what was said of it: nothing, where the Moonship there does not know
    /// what was asked for.
    public static func open(_ way: DeviceWay, within limit: Duration = .seconds(15)) async throws -> DeviceLine {
        let pipe = try await way.pipe()
        do {
            return try await open(pipe, within: limit)
        } catch {
            pipe.close()
            throw error
        }
    }

    static func open(_ pipe: any FilePipe, within limit: Duration) async throws -> DeviceLine {
        let late = Mutex(false)
        let timer = Task {
            guard (try? await Task.sleep(for: limit)) != nil else { return }
            late.withLock { $0 = true }
            pipe.close()
        }
        defer { timer.cancel() }
        var reader = DeviceReader()
        var said = Data()
        do {
            for try await event in pipe.output {
                switch event {
                case .bytes(let bytes):
                    let first = try reader.take(bytes)
                    guard reader.begun else { continue }
                    let line = DeviceLine(pipe, reader, first)
                    line.keepsWatch()
                    return line
                case .stderr(let words): if said.count < 4096 { said.append(words.prefix(4096)) }
                case .status: break
                }
            }
        } catch {
            guard !late.withLock({ $0 }) else { throw LinkFailure.timeout }
            throw error
        }
        try Task.checkCancellation()
        guard !late.withLock({ $0 }) else { throw LinkFailure.timeout }
        throw WayRefused(String(decoding: said, as: UTF8.self))
    }

    /// What came next: one or several at once, and none once it has ended.
    public func next() async throws -> [Said] {
        let first = early.withLock { early in
            defer { early = [] }
            return early
        }
        if !first.isEmpty { return heard(first) }
        for try await event in pipe.output {
            guard case .bytes(let bytes) = event else { continue }
            pulse.withLock { $0.heard = .now }
            let said = try reader.withLock { try $0.take(bytes) }
            if !said.isEmpty { return heard(said) }
        }
        return []
    }

    /// The answer to what the line itself asked is how far it is.
    private func heard(_ said: [Said]) -> [Said] {
        said.map { one in
            guard case .told(let told) = one, told["answer"]?.int == 0 else { return one }
            let asked = pulse.withLock { pulse in
                defer { pulse.asked = nil }
                return pulse.asked
            }
            return .trip(asked.map { .now - $0 } ?? .zero)
        }
    }

    public func say(_ what: String, _ told: [String: ChatValue] = [:]) {
        var told = told
        told["do"] = .string(what)
        guard let frame = try? DeviceReader.frame(told) else { return }
        let goes = out.withLock { out in
            guard !out.ended else { return false }
            out.waiting.append(frame)
            defer { out.sends = true }
            return !out.sends
        }
        // Whoever began goes on with what is said meanwhile, all of it at once.
        if goes { Task.detached(priority: .userInitiated) { await self.sends() } }
    }

    private func sends() async {
        while true {
            let next = out.withLock { out -> Data in
                defer { out.waiting = Data() }
                out.sends = !out.waiting.isEmpty
                return out.waiting
            }
            guard !next.isEmpty else { return }
            do { try await pipe.send(next) } catch { return close() }
        }
    }

    /// `when`: by a clock of this phone, in milliseconds. A line may bring
    /// several at once, and a flick is as quick as its times say.
    public func touch(_ device: String, _ fingers: [DeviceTouch], when: Double) {
        say(
            "touch",
            [
                "device": .string(device), "at": .array(fingers.map(\.told)),
                "when": .number((when * 10).rounded() / 10),
            ])
    }

    /// A line that broke says nothing of that by itself for a long while.
    private func keepsWatch() {
        let task = Task { [weak self] in
            while !Task.isCancelled {
                self?.beat()
                guard (try? await Task.sleep(for: .seconds(2))) != nil else { return }
            }
        }
        beats.withLock { $0 = task }
    }

    private func beat() {
        let (dead, asks) = pulse.withLock { pulse -> (Bool, Bool) in
            let now = ContinuousClock.now
            if let asked = pulse.asked { return (now - max(asked, pulse.heard) > Self.patience, false) }
            pulse.asked = now
            return (false, true)
        }
        if dead { return close() }
        if asks { say("beat", ["ask": .number(0)]) }
    }

    public var active: Bool { !out.withLock { $0.ended } }

    public func close() {
        out.withLock { $0.ended = true }
        beats.withLock { $0?.cancel() }
        pipe.close()
    }
}
