import AVFAudio
import MoonshipBridge
import SwiftUI

// One of the person's computers as an ear, as a window has it: the phone records, the sound goes there
// over the connection it has, and the words come back.

/// Who hears at a computer, by the names it gives them: a model of its own, or a service it has the key of.
struct HeardBy: Codable, Equatable {
    var computer: UUID
    var offer: String
    var model: String

    /// It hears on the computer itself, as one talks.
    var isOwn: Bool { offer == HearingOffer.own }
}

/// Where the sound of somebody who talks comes from.
protocol Recorder: Sendable {
    func start(
        as format: AVAudioFormat, each: @escaping @Sendable (AVAudioPCMBuffer) -> Void,
        loud: @escaping @Sendable (Float) -> Void, stops: @escaping @Sendable () -> Void
    ) async throws
    /// `then`: all that was recorded is told.
    func stop(then: @escaping @Sendable () -> Void)
}

/// What was said, as sound: 16,000 moments a second, two bytes each. It is kept until its words are there.
struct KeptSound: Equatable {
    static let rate = 16_000
    /// Eight minutes, the most a computer takes at once.
    static let most = 8 * 60 * rate * 2
    private(set) var all = Data()
    var isFull: Bool { all.count >= Self.most }

    /// More than a sound beside the microphone.
    var isLong: Bool { all.count > Self.rate * 2 }

    mutating func add(_ piece: Data) { all.append(piece.prefix(max(Self.most - all.count, 0) & ~1)) }

    /// As a file that any service reads.
    var wav: Data {
        var head = Data("RIFF".utf8)
        func put(_ value: Int, _ bytes: Int) {
            head += (0..<bytes).map { UInt8(truncatingIfNeeded: value >> (8 * $0)) }
        }
        put(36 + all.count, 4)
        head += Data("WAVEfmt ".utf8)
        for (value, bytes) in [(16, 4), (1, 2), (1, 2), (Self.rate, 4), (Self.rate * 2, 4), (2, 2), (16, 2)] {
            put(value, bytes)
        }
        head += Data("data".utf8)
        put(all.count, 4)
        return head + all
    }

    static let format = AVAudioFormat(
        commonFormat: .pcmFormatInt16, sampleRate: Double(rate), channels: 1, interleaved: true)

    /// In pieces of a second, in the form of who hears.
    func pieces(as format: AVAudioFormat) -> [AVAudioPCMBuffer] {
        guard let own = Self.format, let converter = AVAudioConverter(from: own, to: format) else { return [] }
        let pieces = SoundPieces(converter, format)
        let made = stride(from: 0, to: all.count, by: Self.rate * 2).compactMap { start -> AVAudioPCMBuffer? in
            let part = all.dropFirst(start).prefix(Self.rate * 2)
            let frames = AVAudioFrameCount(part.count / 2)
            guard let piece = AVAudioPCMBuffer(pcmFormat: own, frameCapacity: frames),
                let to = piece.int16ChannelData?[0]
            else { return nil }
            part.withUnsafeBytes { from in _ = memcpy(to, from.baseAddress, Int(frames) * 2) }
            piece.frameLength = frames
            return pieces.made(of: piece)
        }
        return made + [pieces.rest()].compactMap { $0 }
    }

    /// The part from `start` on, as a model takes it: a number of four bytes for each moment.
    func moments(from start: Int) -> Data {
        guard start < all.count else { return Data() }
        return all.dropFirst(start).withUnsafeBytes { bytes in
            var made = Data(capacity: bytes.count * 2)
            for at in stride(from: 0, to: bytes.count & ~1, by: 2) {
                let one = Int16(littleEndian: bytes.loadUnaligned(fromByteOffset: at, as: Int16.self))
                withUnsafeBytes(of: (Float(one) / 32_768).bitPattern.littleEndian) { made.append(contentsOf: $0) }
            }
            return made
        }
    }
}

/// One of the person's computers hears.
struct ComputerEar: Ear {
    let host: Computer
    let by: HeardBy
    var recorder: @MainActor () -> any Recorder = { Microphone() }

    /// So long the way there may be broken once all is said.
    static var patience = Duration.seconds(10)
    /// Its last words may be a while on their way: it hears all that was said, or the end of it, only
    /// then. And a model that nobody used for a while is loaded first, for which it has three minutes.
    var late: Duration { .seconds(by.isOwn ? 200 : 90) }
    var isLate: Bool { !by.isOwn }

    func listen(
        _ language: String, names: [String], said: KeptSound?, tell: @escaping @MainActor (Heard) -> Void
    ) -> any Hearing {
        ComputerListening(self, language, said, tell)
    }
}

/// A computer hears one who talks into the phone. It records also while the way there is broken, and
/// what was said meanwhile is heard over the next one.
@MainActor private final class ComputerListening: Hearing {
    private let ear: ComputerEar
    private var host: Computer { ear.host }
    /// A code of two letters, as models and services know it.
    private var language: String
    private let tell: @MainActor (Heard) -> Void
    private let recorder: any Recorder
    /// It is told what was said before, and records nothing.
    private let isTold: Bool
    private var sound: KeptSound
    /// When somebody was heard last, and how loud the room is.
    private var heard = ContinuousClock.now
    private var level = TalkLevel()

    /// The connection it is heard over, the stream there, and whether that takes sound already.
    private weak var bridge: Bridge?
    private var stream: UInt32?
    private var listens = false
    /// So much of the sound went there, and what stays of the words that came.
    private var sent = 0
    private var settled = ""
    /// How long the words were as the way broke: until as many are heard anew, those stay.
    private var known = 0

    /// It is to stop; all of the sound is here; nothing more is told.
    private var (ending, whole, over) = (false, false, false)
    private var ends: (() -> Void)?
    private var work: Task<Void, Never>?

    init(
        _ ear: ComputerEar, _ language: String, _ said: KeptSound?, _ tell: @escaping @MainActor (Heard) -> Void
    ) {
        (self.ear, self.language, self.tell) = (ear, SpokenWords.language(language), tell)
        (recorder, isTold, sound) = (ear.recorder(), said != nil, said ?? KeptSound())
        work = Task { await run() }
    }

    var said: KeptSound? { sound.all.isEmpty ? nil : sound }

    func speaks(_ language: String) -> Bool {
        guard !ear.by.isOwn else { return false }
        self.language = SpokenWords.language(language)
        return true
    }

    private func run() async {
        if ear.by.isOwn { Task { await open() } }
        if !isTold, await !record() { return }
        guard !over else { return }
        whole = true
        if ear.by.isOwn { say() } else { await ask() }
    }

    /// Records until it is stopped. Whether it could.
    private func record() async -> Bool {
        guard let format = KeptSound.format else { return false }
        // In the order they were recorded in.
        let (stream, pieces) = AsyncStream.makeStream(of: (sound: Data, loud: Float?).self)
        do {
            try await recorder.start(as: format) { piece in
                guard let all = piece.int16ChannelData?[0] else { return }
                pieces.yield((Data(bytes: all, count: Int(piece.frameLength) * 2), nil))
            } loud: { loud in
                pieces.yield((Data(), loud))
            } stops: { [weak self] in
                Task { @MainActor in self?.finish() }
            }
        } catch {
            fail(.microphone)
            return false
        }
        ends = { [recorder] in recorder.stop { pieces.finish() } }
        if ending || over { ends?() } else { tell(.began) }
        heard = .now
        for await piece in stream {
            if let loud = piece.loud { hear(loud) }
            guard !piece.sound.isEmpty, !over else { continue }
            sound.add(piece.sound)
            say()
            if sound.isFull { finish() }
        }
        return true
    }

    private func hear(_ loud: Float) {
        guard !over, !ending else { return }
        let now = level.of(loud)
        tell(.level(now))
        if now > 0.05 { heard = .now }
        if .now - heard > Talk.silence { finish() }
    }

    /// The way to the computer, or the next one once `last` broke. None where all is said and it is not
    /// there for a while.
    private func way(after last: Bridge?) async -> Bridge? {
        var since: ContinuousClock.Instant?
        while !over {
            if host.online, let bridge = host.bridge, bridge !== last { return bridge }
            if whole {
                if let since, .now - since > ComputerEar.patience { return nil }
                since = since ?? .now
            }
            try? await Task.sleep(for: .milliseconds(100))
        }
        return nil
    }

    // MARK: A model of the computer

    private func open(after last: Bridge? = nil) async {
        let bridge = await way(after: last)
        guard !over else { return }
        guard let bridge else { return fail(.away(host.profile.name)) }
        self.bridge = bridge
        do {
            stream = try bridge.listen(by: ear.by.model, language: language) { [weak self, weak bridge] told in
                if let self, let bridge, bridge === self.bridge { take(told) }
            }
        } catch { broke() }
    }

    private func take(_ told: Result<HearingLine, any Error>) {
        guard !over else { return }
        switch told {
        case .success(.listening):
            listens = true
            say()
        case .success(.words(let more, let open)):
            settled += more
            heard = .now
            if (settled + open).count >= known { words(open) }
        case .success(.slow): tell(.late)
        case .success(.done):
            if known > 0 { words("") }
            end(.ended)
        case .success(.failed(let why)): fail(.said(why))
        case .failure(BridgeFailure.remote(let why)): fail(.said(why))
        case .failure: broke()
        }
    }

    private func words(_ open: String) {
        func trimmed(_ words: String) -> String { words.trimmingCharacters(in: .whitespacesAndNewlines) }
        tell(.words(settled: trimmed(settled), open: trimmed(open)))
    }

    /// The way there broke. It goes on recording, and all of it is heard over the next one.
    private func broke() {
        let last = bridge
        known = max(known, settled.count)
        (bridge, stream, listens, sent, settled) = (nil, nil, false, 0, "")
        Task { await open(after: last) }
    }

    /// What it has not got yet; and once that is all, that it is.
    private func say() {
        guard listens, let stream, let bridge else { return }
        let more = sound.moments(from: sent)
        sent = sound.all.count
        if !more.isEmpty { bridge.say(more, on: stream) }
        guard whole else { return }
        listens = false
        bridge.say(Data(), on: stream)
    }

    // MARK: A service

    private func ask() async {
        guard !sound.all.isEmpty else { return end(.ended) }
        guard let bridge = await way(after: nil) else { return fail(.away(host.profile.name)) }
        do {
            settled = try await bridge.hear(sound.wav, by: ear.by.offer, model: ear.by.model, language: language)
            guard !over else { return }
            words("")
            end(.ended)
        } catch BridgeFailure.remote(let why) { fail(.said(why)) } catch { fail(.away(host.profile.name)) }
    }

    // MARK: The end

    private func fail(_ why: TalkTrouble) { end(.failed(why)) }

    private func end(_ told: Heard) {
        guard !over else { return }
        close()
        tell(told)
    }

    private func close() {
        over = true
        ends?()
        if let stream { bridge?.discard(stream) }
        stream = nil
    }

    func finish() {
        guard !over, !ending else { return }
        ending = true
        ends?()
    }

    func cancel() {
        guard !over else { return }
        close()
        work?.cancel()
    }
}
