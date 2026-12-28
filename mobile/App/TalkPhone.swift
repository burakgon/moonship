import AVFAudio
import MoonshipBridge
import Speech

// The phone as an ear: what is said is heard on it, by the system's own recognizers, and does not
// leave it.

/// What the phone itself can hear of a language.
enum OwnEar: Equatable {
    case hears
    /// It can once it has fetched it.
    case fetches
    /// It does not know this language.
    case never
}

enum PhoneHearing {
    /// Which of the system's recognizers hears a language, as it names that one. Neither knows all
    /// languages: Turkish only the one that also writes what is dictated to the keyboard.
    enum Recognizer: Equatable {
        case speech(Locale)
        case dictation(Locale)

        fileprivate func module() -> any SpeechModule {
            switch self {
            case .speech(let locale):
                SpeechTranscriber(
                    locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults],
                    attributeOptions: [])
            case .dictation(let locale):
                DictationTranscriber(
                    locale: locale, contentHints: [], transcriptionOptions: [.punctuation],
                    reportingOptions: [.volatileResults, .frequentFinalization], attributeOptions: [])
            }
        }
    }

    /// Those that hear `language`: the ones that are there, else the one to be fetched for it.
    static func recognizers(_ language: String) async -> (all: [Recognizer], here: Bool) {
        let wanted = Locale(identifier: language)
        func has(_ all: [Locale], _ one: Locale) -> Bool {
            all.contains { $0.identifier(.bcp47) == one.identifier(.bcp47) }
        }
        let speech = SpeechTranscriber.isAvailable ? await SpeechTranscriber.supportedLocale(equivalentTo: wanted) : nil
        let dictation = await DictationTranscriber.supportedLocale(equivalentTo: wanted)
        var here = [Recognizer]()
        if let speech, has(await SpeechTranscriber.installedLocales, speech) { here.append(.speech(speech)) }
        if let dictation, has(await DictationTranscriber.installedLocales, dictation) {
            here.append(.dictation(dictation))
        }
        if !here.isEmpty { return (here, true) }
        let fetched = speech.map(Recognizer.speech) ?? dictation.map(Recognizer.dictation)
        return (fetched.map { [$0] } ?? [], false)
    }

    static func ear(_ language: String) async -> OwnEar {
        let (all, here) = await recognizers(language)
        return all.isEmpty ? .never : here ? .hears : .fetches
    }

    /// Every language it can have, as tags.
    static func languages() async -> [String] {
        var all = await DictationTranscriber.supportedLocales
        if SpeechTranscriber.isAvailable { all += await SpeechTranscriber.supportedLocales }
        return all.map { $0.identifier(.bcp47) }
    }

    /// The system keeps the words of a language for the apps that asked for it, and each may have so many: with
    /// all of them taken, the one asked for first goes.
    fileprivate static func reserve(_ module: any SpeechModule) async {
        guard let locale = (module as? any LocaleDependentSpeechModule)?.selectedLocales.first else { return }
        let all = await AssetInventory.reservedLocales
        guard !all.contains(where: { $0.identifier(.bcp47) == locale.identifier(.bcp47) }) else { return }
        if all.count >= AssetInventory.maximumReservedLocales, let first = all.first {
            await AssetInventory.release(reservedLocale: first)
        }
        _ = try? await AssetInventory.reserve(locale: locale)
    }

    /// Fetches `language`; `told` says how far it is, from 0 to 1.
    static func fetch(_ language: String, told: @escaping @MainActor (Double) -> Void) async throws {
        let (all, here) = await recognizers(language)
        guard let module = all.first?.module(), !here else { return }
        await reserve(module)
        guard let request = try await AssetInventory.assetInstallationRequest(supporting: [module]) else { return }
        let progress = request.progress
        let telling = Task {
            while !Task.isCancelled {
                await told(progress.fractionCompleted)
                try? await Task.sleep(for: .milliseconds(250))
            }
        }
        defer { telling.cancel() }
        try await request.downloadAndInstall()
    }
}

/// This phone hears by itself, by the first of `recognizers` that works.
struct PhoneEar: Ear {
    let recognizers: [PhoneHearing.Recognizer]

    func listen(
        _ language: String, names: [String], said: KeptSound?, tell: @escaping @MainActor (Heard) -> Void
    ) -> any Hearing {
        PhoneListening(recognizers, names: names, said: said, tell: tell)
    }
}

/// The phone hears one who talks: the microphone's sound goes to a recognizer, and its words come.
@MainActor private final class PhoneListening: Hearing {
    private let names: [String]
    let said: KeptSound?
    private let tell: @MainActor (Heard) -> Void
    private let microphone = Microphone()
    private var sound: AsyncStream<AnalyzerInput>.Continuation?
    private var analyzer: SpeechAnalyzer?
    private var work: Task<Void, Never>?
    private var (settled, open) = ("", "")
    private var level = TalkLevel()
    /// When a word was heard last.
    private var heard = ContinuousClock.now
    private var (ending, over) = (false, false)
    /// The first time after the phone was started the system takes a while to get ready.
    var late: Duration? { analyzer == nil ? .seconds(20) : nil }

    init(
        _ recognizers: [PhoneHearing.Recognizer], names: [String], said: KeptSound?,
        tell: @escaping @MainActor (Heard) -> Void
    ) {
        (self.names, self.said, self.tell) = (names, said, tell)
        work = Task { await run(recognizers) }
    }

    private func run(_ recognizers: [PhoneHearing.Recognizer]) async {
        for (at, recognizer) in recognizers.enumerated() {
            do {
                try await hear(by: recognizer.module())
                return end(.ended)
            } catch is Microphone.None {
                return end(.failed(.microphone))
            } catch {
                // One that cannot begin leaves it to the next.
                guard !over, !ending || said != nil, settled.isEmpty, open.isEmpty, at + 1 < recognizers.count else {
                    return end(.failed(.other))
                }
                microphone.stop {}
            }
        }
        end(.failed(.language))
    }

    private func hear(by module: any SpeechModule) async throws {
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [module]) else {
            throw CancellationError()
        }
        guard !over, !ending || said != nil else { return }
        // The microphone first: what is said until the recognizer is ready waits in the stream.
        let (stream, sound) = AsyncStream.makeStream(of: AnalyzerInput.self)
        self.sound = sound
        if let said {
            for piece in said.pieces(as: format) { sound.yield(AnalyzerInput(buffer: piece)) }
            sound.finish()
            ending = true
        } else {
            try await microphone.start(as: format) { piece in
                sound.yield(AnalyzerInput(buffer: piece))
            } loud: { [weak self] loud in
                Task { @MainActor in self?.hear(loud) }
            } stops: { [weak self] in
                Task { @MainActor in self?.finish() }
            }
            if over || ending { ends() } else { tell(.began) }
        }
        heard = .now
        await PhoneHearing.reserve(module)
        let analyzer = SpeechAnalyzer(modules: [module])
        if !names.isEmpty {
            let context = AnalysisContext()
            context.contextualStrings[.general] = names
            try await analyzer.setContext(context)
        }
        try await analyzer.start(inputSequence: stream)
        self.analyzer = analyzer
        // Stopped before it was ready: what was said until then is written out, and has its time from now on.
        if ending {
            tell(.words(settled: settled, open: open))
            try await analyzer.finalizeAndFinishThroughEndOfInput()
        }
        switch module {
        case let module as SpeechTranscriber:
            for try await one in module.results { take(String(one.text.characters), one.isFinal) }
        case let module as DictationTranscriber:
            for try await one in module.results { take(String(one.text.characters), one.isFinal) }
        default: break
        }
    }

    private func end(_ told: Heard) {
        guard !over else { return }
        over = true
        ends()
        tell(told)
    }

    /// Nothing more is recorded. What was by then is heard.
    private func ends() { microphone.stop { [sound] in sound?.finish() } }

    private func take(_ words: String, _ isFinal: Bool) {
        guard !over else { return }
        if words != open { heard = .now }
        if isFinal {
            // Each part comes with the blank before it, or without one.
            let part = words.trimmingCharacters(in: .whitespacesAndNewlines)
            settled += settled.isEmpty || part.isEmpty ? part : " " + part
            open = ""
        } else {
            open = words.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        tell(.words(settled: settled, open: open))
    }

    private func hear(_ loud: Float) {
        guard !over, !ending else { return }
        tell(.level(level.of(loud)))
        if .now - heard > Talk.silence { finish() }
    }

    func finish() {
        guard !over, !ending else { return }
        ending = true
        ends()
        guard let analyzer else { return }
        Task { try? await analyzer.finalizeAndFinishThroughEndOfInput() }
    }

    func cancel() {
        guard !over else { return }
        over = true
        ends()
        work?.cancel()
        if let analyzer { Task { await analyzer.cancelAndFinishNow() } }
    }
}

/// The phone's microphone, in pieces of a twentieth of a second.
final class Microphone: Recorder, @unchecked Sendable {
    private let engine = AVAudioEngine()
    /// One for all of them: as one begins where another ends, the sound of the phone is let go before it is
    /// taken again.
    private static let queue = DispatchQueue(label: "microphone")
    private var watching = [any NSObjectProtocol]()
    private var runs = false
    /// Hands on the last of its sound.
    private var last: (() -> Void)?

    /// It could not be had.
    struct None: Error {}

    /// Begins, away from the main thread: the system may take its time for it. `each` has the sound
    /// in `format`, `loud` how loud a piece is; `stops`: something else took the microphone.
    func start(
        as format: AVAudioFormat, each: @escaping @Sendable (AVAudioPCMBuffer) -> Void,
        loud: @escaping @Sendable (Float) -> Void, stops: @escaping @Sendable () -> Void
    ) async throws {
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, any Error>) in
            Self.queue.async { [self] in
                do {
                    try begin(format, each, loud, stops)
                    done.resume()
                } catch {
                    end()
                    done.resume(throwing: None())
                }
            }
        }
    }

    private func begin(
        _ format: AVAudioFormat, _ each: @escaping @Sendable (AVAudioPCMBuffer) -> Void,
        _ loud: @escaping @Sendable (Float) -> Void, _ stops: @escaping @Sendable () -> Void
    ) throws {
        let session = AVAudioSession.sharedInstance()
        try session.setCategory(.record, mode: .default, options: .allowBluetoothHFP)
        try session.setActive(true)
        runs = true
        let own = engine.inputNode.outputFormat(forBus: 0)
        guard own.sampleRate > 0, own.channelCount > 0, let converter = AVAudioConverter(from: own, to: format) else {
            throw None()
        }
        let pieces = SoundPieces(converter, format)
        try engine.inputNode.installAudioTap(
            onBus: 0, bufferSize: AVAudioFrameCount(own.sampleRate / 20), format: own
        ) { piece, _ in
            let piece = AVAudioPCMBuffer(copying: piece)
            loud(SoundPieces.loud(piece))
            if let made = pieces.made(of: piece) { each(made) }
        }
        last = { if let made = pieces.rest() { each(made) } }
        engine.prepare()
        try engine.start()
        let center = NotificationCenter.default
        // A call, or another app that records.
        watching.append(
            center.addObserver(forName: AVAudioSession.didBecomeInactiveNotification, object: session, queue: nil) {
                _ in
                stops()
            })
        // Another microphone: this engine stands still from here on.
        watching.append(
            center.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: nil) { _ in stops() })
    }

    func stop(then: @escaping @Sendable () -> Void) {
        Self.queue.async { [self] in
            end()
            then()
        }
    }

    private func end() {
        watching.forEach(NotificationCenter.default.removeObserver)
        watching = []
        guard runs else { return }
        runs = false
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        last?()
        last = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}

/// Pieces of the microphone's sound in the form that who hears takes them.
final class SoundPieces: @unchecked Sendable {
    private let converter: AVAudioConverter
    private let format: AVAudioFormat

    init(_ converter: AVAudioConverter, _ format: AVAudioFormat) { (self.converter, self.format) = (converter, format) }

    /// What is ready once this piece came: the system keeps the end of each until more comes, up to a
    /// quarter of a second.
    func made(of piece: AVAudioPCMBuffer) -> AVAudioPCMBuffer? { turned(piece, room: piece.frameLength) }

    /// What was kept, once no more comes.
    func rest() -> AVAudioPCMBuffer? { turned(nil, room: 16_384) }

    private func turned(_ piece: AVAudioPCMBuffer?, room: AVAudioFrameCount) -> AVAudioPCMBuffer? {
        let most = Double(room) * format.sampleRate / converter.inputFormat.sampleRate
        guard let made = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(most) + 32) else {
            return nil
        }
        nonisolated(unsafe) var given = piece
        let isLast = piece == nil
        var wrong: NSError?
        converter.convert(to: made, error: &wrong) { _, status in
            guard let piece = given else {
                status.pointee = isLast ? .endOfStream : .noDataNow
                return nil
            }
            given = nil
            status.pointee = .haveData
            return piece
        }
        return wrong == nil && made.frameLength > 0 ? made : nil
    }

    /// The root of the mean square of what a piece holds.
    static func loud(_ piece: AVAudioPCMBuffer) -> Float {
        guard let all = piece.floatChannelData?[0], piece.frameLength > 0 else { return 0 }
        var sum: Float = 0
        for at in 0..<Int(piece.frameLength) { sum += all[at] * all[at] }
        return (sum / Float(piece.frameLength)).squareRoot()
    }
}
