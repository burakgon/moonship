import AVFAudio
import MoonshipBridge
import SwiftUI

/// Why nothing of an answer is read.
enum AloudLost: Equatable {
    /// This device has no voice at all.
    case voiceless
    /// The voice that was asked never began.
    case silent

    var words: LocalizedStringResource {
        switch self {
        case .voiceless: "This could not be read aloud: this device has no voice of its own."
        case .silent: "This could not be read aloud: no voice of this device began to read."
        }
    }
}

/// Who says the words of an answer. What it tells is told with the number of the words it was given.
@MainActor protocol AloudVoice: AnyObject {
    /// Says these after those it was given before, `rate` times as fast as people talk.
    func say(_ id: Int, _ words: String, language: String?, rate: Double)
    /// Is silent at once, and forgets what it was given.
    func stop()
}

@MainActor protocol AloudHears: AnyObject {
    func begins(_ id: Int)
    /// It says these of the letters it was given, in UTF-16.
    func says(_ id: Int, _ from: Int, _ to: Int)
    func done(_ id: Int)
    /// Something else is to be heard now, as a call.
    func hushed()
}

/// An answer that is read aloud: which one, how far it is, and what the person does with it. For the voice a
/// pause is a stop: going on, another speed and a press on a word all say anew from a word on; where no voice
/// tells its words, from the sentence.
@MainActor @Observable final class AloudReading: AloudHears {
    /// What is lit of the answer: a block, in it the word, or the sentence of a voice that tells no words.
    struct Light: Equatable {
        let block: [[Int]]
        let places: [AloudPlace]
        let isWord: Bool
    }

    static let rates = [0.75, 1, 1.25, 1.5]

    let item: String
    private(set) var speech: AloudSpeech
    private(set) var isPaused = false
    /// The voice takes its time to begin.
    private(set) var prepares = false
    private(set) var rate: Double
    private(set) var light: Light?
    /// The person went to read elsewhere: what is read goes out of sight, until they come back to it or ask
    /// for it.
    var apart = false
    /// Until when the view is the person's, who moved it themselves.
    @ObservationIgnored var rests = ContinuousClock.now

    @ObservationIgnored private let voice: any AloudVoice
    /// So long a voice may take before that is said, and before it is given up.
    @ObservationIgnored private let slow: Duration
    @ObservationIgnored private let lost: Duration
    @ObservationIgnored private let over: @MainActor (_ failed: Bool) -> Void
    /// What the voice has, and the number of the first of it: what it still tells of what it had before counts
    /// for nothing.
    @ObservationIgnored private var parts = [AloudSpeech.Part]()
    @ObservationIgnored private var first = 0
    @ObservationIgnored private var next = 0
    @ObservationIgnored private var at = 0
    @ObservationIgnored private var late: Task<Void, Never>?
    @ObservationIgnored private var seen = 0
    @ObservationIgnored private(set) var ended = false

    /// The one that is read now: there is never a second one.
    private static weak var now: AloudReading?

    init(
        _ item: String, _ speech: AloudSpeech, rate: Double, voice: any AloudVoice, slow: Duration = .seconds(1),
        lost: Duration = .seconds(12), over: @escaping @MainActor (_ failed: Bool) -> Void
    ) {
        (self.item, self.speech, self.rate, self.voice) = (item, speech, rate, voice)
        (self.slow, self.lost, self.over) = (slow, lost, over)
    }

    /// Its chat went without a word to it, as with a window that is closed.
    isolated deinit {
        guard !ended else { return }
        late?.cancel()
        voice.stop()
        LitScreen.keep(self, false)
    }

    /// Reads from its beginning, and nothing else is read any more, nor anybody heard.
    func begin() {
        Self.ends()
        Talk.now?.finish()
        Self.now = self
        reads(from: 0)
    }

    /// Ends what is read, as somebody begins to talk.
    static func ends() { now?.end() }

    private func part(_ id: Int) -> AloudSpeech.Part? {
        guard !ended, !isPaused, parts.indices.contains(id - first) else { return nil }
        return parts[id - first]
    }

    private func reads(from place: Int) {
        guard !ended else { return }
        voice.stop()
        (at, isPaused) = (place, false)
        parts = speech.parts(from: place)
        first = next
        next += parts.count
        guard !parts.isEmpty else { return end() }
        // Nobody touches the screen while they listen.
        LitScreen.keep(self, true)
        waits()
        for (n, part) in parts.enumerated() {
            voice.say(first + n, speech.words(part.from, part.to), language: part.language, rate: rate)
        }
    }

    /// One that says nothing for so long never will.
    private func waits() {
        late?.cancel()
        late = Task { [weak self, slow, lost] in
            try? await Task.sleep(for: slow)
            guard !Task.isCancelled else { return }
            self?.prepares = true
            try? await Task.sleep(for: lost - slow)
            guard !Task.isCancelled else { return }
            self?.end(failed: true)
        }
    }

    private func heard() {
        late?.cancel()
        if prepares { prepares = false }
    }

    func begins(_ id: Int) {
        guard let part = part(id) else { return }
        heard()
        at = part.from
        lights(part.from, part.to, isWord: false)
    }

    func says(_ id: Int, _ from: Int, _ to: Int) {
        // Some tell a place that is none of theirs.
        guard let part = part(id), from >= 0, to > from, part.from + from < part.to else { return }
        at = part.from + from
        lights(at, min(part.from + to, part.to), isWord: true)
    }

    private func lights(_ from: Int, _ to: Int, isWord: Bool) {
        let places = speech.written(from, to)
        // What is only said, as "line" before a number, leaves the light where it was.
        guard !places.isEmpty else { return }
        let next = Light(block: speech.block(at: from)?.paths ?? [], places: places, isWord: isWord)
        if light != next { light = next }
    }

    func done(_ id: Int) {
        guard part(id) != nil else { return }
        if id == next - 1 { end() } else { waits() }
    }

    func hushed() { pause() }

    func pause() {
        guard !ended, !isPaused else { return }
        isPaused = true
        heard()
        voice.stop()
        LitScreen.keep(self, false)
    }

    func goOn() { if isPaused { reads(from: at) } }

    /// A press on what was written there: it is read from that word on. False where nothing of it is said.
    @discardableResult func press(_ path: [Int], _ offset: Int) -> Bool {
        guard let from = speech.said(of: path, at: offset) else { return false }
        back()
        reads(from: from)
        return true
    }

    /// The person folded or opened a part of it: what is to be read now is this. It goes on where it was, and ends
    /// where that is folded away with all after it.
    func reads(_ other: AloudSpeech) {
        guard !ended else { return }
        let place = speech.written(at, at + 1).first
        guard let to = place.flatMap({ other.said(of: $0.path, at: $0.from) }) else {
            speech = other
            return end()
        }
        speech = other
        if isPaused { at = to } else { reads(from: to) }
    }

    /// The view goes along again.
    func back() {
        rests = .now
        apart = false
    }

    /// What is paused stays paused.
    func reads(at rate: Double) {
        guard rate != self.rate else { return }
        self.rate = rate
        if !isPaused { reads(from: at) }
    }

    func end(failed: Bool = false) {
        guard !ended else { return }
        ended = true
        late?.cancel()
        voice.stop()
        LitScreen.keep(self, false)
        if Self.now === self { Self.now = nil }
        over(failed)
    }

    /// Its bar is in sight, or no longer. Out of sight it waits, paused; one that is made anew, as while a phone
    /// is folded or turned, goes on.
    func isSeen(_ isSeen: Bool) {
        seen += isSeen ? 1 : -1
        guard seen <= 0 else { return }
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            if let self, self.seen <= 0 { pause() }
        }
    }
}

/// The device's own voices: nothing of an answer goes to anybody else.
@MainActor final class PhoneVoice: NSObject, AloudVoice, AVSpeechSynthesizerDelegate {
    private final class Words: AVSpeechUtterance {
        let id: Int
        init(_ id: Int, _ words: String) {
            self.id = id
            super.init(string: words)
        }
        @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }
    }

    weak var hears: (any AloudHears)?
    private let speaker = AVSpeechSynthesizer()
    private var voices = [String: AVSpeechSynthesisVoice?]()

    override init() {
        super.init()
        speaker.delegate = self
        // The system takes and gives back the sound for it, beside the microphone of the app.
        speaker.usesApplicationAudioSession = false
    }

    func say(_ id: Int, _ words: String, language: String?, rate: Double) {
        let one = Words(id, words)
        one.voice = voice(language)
        one.rate = Self.rate(rate)
        speaker.speak(one)
    }

    func stop() { speaker.stopSpeaking(at: .immediate) }

    /// The rate that is so many times as fast as people talk: at 0.5 the voices talk so, and above it a little
    /// more is much faster.
    static func rate(_ speed: Double) -> Float { Float(0.5 * (speed <= 1 ? speed : 1 + (speed - 1) / 3)) }

    /// The best voice of that language on this device; without one, that of the device's own language.
    private func voice(_ language: String?) -> AVSpeechSynthesisVoice? {
        guard let language else { return nil }
        if let known = voices[language] { return known }
        let home = Locale.current.region?.identifier ?? ""
        func rank(_ voice: AVSpeechSynthesisVoice) -> (Int, Int) {
            (voice.quality.rawValue, voice.language.hasSuffix("-" + home) ? 1 : 0)
        }
        let own = AVSpeechSynthesisVoice.speechVoices().filter {
            $0.language.prefix { $0 != "-" } == language && $0.quality != .default
                && !$0.voiceTraits.contains(.isNoveltyVoice)
        }
        // Of the plain ones the system knows which it speaks with.
        let best = own.max { rank($0) < rank($1) } ?? AVSpeechSynthesisVoice(language: Self.tag(language, home))
        voices[language] = .some(best)
        return best
    }

    /// The language as it is spoken here, where the device has a voice for that.
    private static func tag(_ language: String, _ region: String) -> String {
        let all = AVSpeechSynthesisVoice.speechVoices().map(\.language)
        let here = language + "-" + region
        if all.contains(here) { return here }
        let usual = ["en": "en-US", "pt": "pt-BR", "es": "es-ES", "fr": "fr-FR", "zh": "zh-CN", "nl": "nl-NL"][language]
        return usual ?? all.first { $0.hasPrefix(language + "-") } ?? language
    }

    private nonisolated func tells(
        _ words: AVSpeechUtterance, _ what: @escaping @MainActor @Sendable (any AloudHears, Int) -> Void
    ) {
        guard let id = (words as? Words)?.id else { return }
        DispatchQueue.main.async { [weak self] in
            MainActor.assumeIsolated { if let hears = self?.hears { what(hears, id) } }
        }
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didStart utterance: AVSpeechUtterance) {
        tells(utterance) { $0.begins($1) }
    }

    nonisolated func speechSynthesizer(
        _ synthesizer: AVSpeechSynthesizer, willSpeakRangeOfSpeechString characterRange: NSRange,
        utterance: AVSpeechUtterance
    ) {
        let (from, to) = (characterRange.location, characterRange.location + characterRange.length)
        tells(utterance) { $0.says($1, from, to) }
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        tells(utterance) { $0.done($1) }
    }

    /// Nobody here pauses it: a call does.
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didPause utterance: AVSpeechUtterance) {
        tells(utterance) { hears, _ in hears.hushed() }
    }
}

extension ChatFeed {
    /// Whether an answer can be read aloud: it is whole, and has words.
    func readsAloud(_ answer: ChatItem) -> Bool { !answer.open && !answer.copied.isEmpty }

    /// Reads an answer aloud, and nothing else any more.
    func readAloud(_ answer: ChatItem) {
        let voice = PhoneVoice()
        let blocks = read.blocks(answer)
        // What is folded away is not read, and what a person opened is.
        let told = { [drawings] in
            AloudSpeech(blocks) { drawings.folds[.init(row: answer.id, path: $0)]?.isOpen }
        }
        let speech = told()
        // A picture alone says nothing.
        guard !speech.isEmpty else { return }
        guard !AVSpeechSynthesisVoice.speechVoices().isEmpty else { return aloudFailed = .voiceless }
        let reading = AloudReading(answer.id, speech, rate: Preferences.shared.aloudRate, voice: voice) {
            [weak self] failed in
            self?.aloud = nil
            self?.aloudFailed = failed ? .silent : nil
        }
        voice.hears = reading
        drawings.folded = { [weak reading] row in if row == reading?.item { reading?.reads(told()) } }
        aloudFailed = nil
        reading.begin()
        if !reading.ended { aloud = reading }
    }
}
