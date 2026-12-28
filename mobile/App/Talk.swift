import MoonshipBridge
import SwiftUI

// Talking instead of typing: what a person says stands in a field as words while they say it, for
// them to read and to send. Who hears it is an `Ear`: this phone itself, or one of the person's
// computers.

/// What an ear tells while it hears.
enum Heard: Equatable {
    /// The microphone is on.
    case began
    /// All that was heard since then: `settled` stays as it is, `open` may still change.
    case words(settled: String, open: String)
    /// How loud it is, from 0 to 1.
    case level(Float)
    /// Nothing more comes: it was stopped, or nobody said a word for a while.
    case ended
    /// It hears no more, because of this.
    case failed(TalkTrouble)
}

/// What kept an ear from hearing.
enum TalkTrouble: Equatable {
    /// The app may not use the microphone.
    case refused
    /// Another app has it, or there is none.
    case microphone
    /// Who hears cannot hear this language, or has yet to fetch it.
    case language
    /// Who hears was not reached: the computer of this name.
    case away(String)
    /// It broke off for a reason of its own.
    case other
}

/// One who hears what a person says.
@MainActor protocol Ear {
    /// Listens in the language of the tag `language`; `names` are written as they are here, where
    /// they are heard.
    func listen(_ language: String, names: [String], tell: @escaping @MainActor (Heard) -> Void) -> any Hearing
}

/// What is being heard.
@MainActor protocol Hearing: AnyObject {
    /// Nothing more is said: the last words come, and then that it ended.
    func finish()
    /// Nothing of it is wanted any more.
    func cancel()
}

/// Somewhere words are written, and can be said.
@MainActor protocol SpokenInto: AnyObject {
    /// What stands there, and where its caret is. What is said is written as by its person's hand.
    var spoken: SpokenField { get set }
    /// The card that the empty field is for now, by what tells it from others; nil where it is for none.
    var card: String? { get }
    /// Writes what is said. Where it is the first in the field it is for `card`, whichever stands there now.
    func says(_ field: SpokenField, for card: String?)
}

extension SpokenInto {
    var card: String? { nil }
    func says(_ field: SpokenField, for card: String?) { spoken = field }
}

extension StartDraft: SpokenInto {
    var spoken: SpokenField {
        get { SpokenField(words, caret, in: words) }
        set {
            write(newValue.text, for: id)
            caret = newValue.marked
        }
    }
}

extension SpokenField {
    /// A field's words with where its caret is; at their end where that is not known, or was that of
    /// other words.
    init(_ text: String, _ caret: TextSelection?, in words: String) {
        guard case .selection(let range)? = caret?.indices, range.lowerBound >= words.startIndex,
            range.upperBound <= words.endIndex
        else {
            self.init(text)
            return
        }
        let start = words.distance(from: words.startIndex, to: range.lowerBound)
        self.init(text, start..<start + words.distance(from: range.lowerBound, to: range.upperBound))
    }

    /// Its caret, or what is marked, for its field.
    var marked: TextSelection {
        let start = text.index(text.startIndex, offsetBy: selection.lowerBound)
        return TextSelection(range: start..<text.index(start, offsetBy: selection.count))
    }
}

/// What is said over the field about talking.
enum TalkNote: Equatable {
    case nothing
    case trouble(TalkTrouble)
    /// What was said was taken back, and can be brought again.
    case dropped(String)

    /// How long it stands there.
    var stays: Duration {
        switch self {
        case .nothing: .seconds(2.5)
        case .dropped: .seconds(10)
        case .trouble: .seconds(20)
        }
    }
}

/// Talking into one field. The words come while the person speaks, and they may write there
/// meanwhile. Only one field of the app listens at a time.
@MainActor @Observable
final class Talk {
    enum Phase {
        case idle
        /// The microphone is not on yet.
        case begins
        case listens
        /// It was stopped, and the last words are on their way.
        case ends
    }

    private(set) var phase = Phase.idle
    var isBusy: Bool { phase != .idle }
    /// The language it listens in, as a tag.
    private(set) var language = ""
    private(set) var since = ContinuousClock.now
    let bars = TalkBars()
    var note: TalkNote? {
        didSet {
            fading?.cancel()
            guard let note else { return }
            fading = Task { [weak self] in
                try? await Task.sleep(for: note.stays)
                if !Task.isCancelled { self?.note = nil }
            }
        }
    }
    /// What stands there goes as soon as its last words are there.
    private(set) var sends = false

    @ObservationIgnored private weak var field: (any SpokenInto)?
    @ObservationIgnored private var ear: (any Ear)?
    @ObservationIgnored private var names = [String]()
    @ObservationIgnored private var hearing: (any Hearing)?
    @ObservationIgnored private var landing: SpokenLanding?
    /// What is done once the last words are there, and whether also where nobody said any.
    @ObservationIgnored private var then: (act: @MainActor () -> Void, silent: Bool)?
    /// The card that stood over the empty field as the person began to talk: what they say is for that
    /// one, and for none that comes while they do.
    @ObservationIgnored private(set) var card: String?
    /// Counts what listens: what an earlier one tells late is not heard.
    @ObservationIgnored private var turn = 0
    @ObservationIgnored private var waiting: Task<Void, Never>?
    @ObservationIgnored private var fading: Task<Void, Never>?
    @ObservationIgnored private var leaving: NSObjectProtocol?
    @ObservationIgnored private var awake: Awake?
    /// How many views of its field are in sight.
    @ObservationIgnored private var seen = 0

    /// The one that listens now.
    private(set) static weak var now: Talk?
    /// So long the last words may take after it was stopped.
    static var late = Duration.seconds(6)
    /// After so long without a word it stops by itself.
    static let silence = Duration.seconds(30)

    init(into field: any SpokenInto) { self.field = field }

    /// Its field went without a word to it, as with a computer that is taken away or a window that is closed:
    /// nobody is there any more to stop it.
    isolated deinit {
        guard hearing != nil else { return }
        hearing?.cancel()
        if let leaving { NotificationCenter.default.removeObserver(leaving) }
        if Self.now == nil { UIApplication.shared.isIdleTimerDisabled = false }
        awake?.end()
    }

    /// The microphone was pressed: `find` says who hears, and in which language. Where the person has
    /// to say so first, `asks` asks them.
    func begin(
        names: [String] = [], _ find: @escaping @MainActor () async -> Ears.Found, asks: @escaping @MainActor () -> Void
    ) {
        guard !isBusy, let field else { return }
        card = field.card
        note = nil
        phase = .begins
        bars.clear()
        (language, since) = ("", .now)
        turn += 1
        let mine = turn
        Task { [weak self] in
            let found = await find()
            // Taken back meanwhile.
            guard let self, mine == turn else { return }
            switch found {
            case .ear(let ear, let language): listen(by: ear, language, names)
            case .trouble(let why): end(.trouble(why))
            case .asks:
                over()
                asks()
            }
        }
    }

    /// Listens by `ear` in `language`. What listened elsewhere ends, and has its words.
    func start(_ ear: any Ear, _ language: String, names: [String] = []) {
        card = field?.card
        listen(by: ear, language, names)
    }

    private func listen(by ear: any Ear, _ language: String, _ names: [String]) {
        guard hearing == nil, let field else { return }
        if let other = Self.now, other !== self { other.finish() }
        Self.now = self
        note = nil
        landing = SpokenLanding(field.spoken)
        since = .now
        bars.clear()
        // Nobody touches the screen while they talk.
        UIApplication.shared.isIdleTimerDisabled = true
        // Behind another app, or the lock, nothing is heard: what was said by then is written out.
        leaving = NotificationCenter.default.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.leaves() }
        }
        listen(ear, language, names)
    }

    private func listen(_ ear: any Ear, _ language: String, _ names: [String]) {
        (self.ear, self.language, self.names) = (ear, language, names)
        phase = .begins
        turn += 1
        let mine = turn
        hearing = ear.listen(language, names: names) { [weak self] heard in
            if let self, mine == turn { hear(heard) }
        }
    }

    /// From here on it is another language: what was said until now stays.
    func speak(_ language: String, by other: (any Ear)? = nil) {
        guard let ear = other ?? ear, let field, isBusy, phase != .ends, language != self.language else { return }
        turn += 1
        hearing?.cancel()
        landing?.settle(field.spoken)
        listen(ear, language, names)
    }

    private func hear(_ heard: Heard) {
        switch heard {
        case .began: if phase == .begins { phase = .listens }
        case .words(let settled, let open):
            let words = [settled, open].map { SpokenWords.withoutFillers($0, language: language) }
            put(words.filter { !$0.isEmpty }.joined(separator: " "))
        case .level(let level): bars.hear(level)
        case .ended: end(landing?.any == true ? nil : .nothing)
        case .failed(let why): end(.trouble(why))
        }
    }

    private func put(_ words: String) {
        if phase == .begins { phase = .listens }
        guard let field, let next = landing?.put(words, language: language, in: field.spoken) else { return }
        field.says(next, for: card)
    }

    /// It is stopped: the words that are still on their way come, and `then` is done, unless
    /// something keeps them from coming; `silent`: also where nothing was said and nothing stands there.
    func finish(silent: Bool = false, then: (@MainActor () -> Void)? = nil) {
        guard isBusy else { return }
        // Nobody hears yet: there is nothing to wait for.
        if hearing == nil {
            if let then { self.then = (then, silent) }
            return end(.nothing)
        }
        if let then { (self.then, sends) = ((then, silent), true) }
        guard phase != .ends else { return }
        phase = .ends
        let mine = turn
        hearing?.finish()
        guard isBusy, turn == mine else { return }
        // Whoever hears may never answer: what stands there by then is what was said.
        waiting = Task { [weak self] in
            try? await Task.sleep(for: Self.late)
            guard !Task.isCancelled, let self, turn == mine else { return }
            hearing?.cancel()
            end(landing?.any == true ? nil : .nothing)
        }
    }

    private func end(_ note: TalkNote?) {
        let last = then
        let holds = ChatAsk.words(field?.spoken.text ?? "") != nil
        over()
        // With nothing said, what was written there before goes.
        if let last, note == nil || note == .nothing && (holds || last.silent) { return last.act() }
        self.note = note
    }

    private func over() {
        turn += 1
        waiting?.cancel()
        (waiting, then, hearing, landing, sends, phase) = (nil, nil, nil, nil, false, .idle)
        if let leaving { NotificationCenter.default.removeObserver(leaving) }
        leaving = nil
        if Self.now === self { UIApplication.shared.isIdleTimerDisabled = false }
        awake?.end()
        awake = nil
        if Self.now === self { Self.now = nil }
    }

    /// What was said since it began is taken back; it can be brought again.
    func drop() {
        guard isBusy else { return }
        hearing?.cancel()
        let back = field.flatMap { landing?.back(from: $0.spoken) }
        over()
        note = nil
        guard let back, let field else { return }
        field.says(back.field, for: card)
        note = .dropped(back.words)
    }

    /// Its field goes for good: nobody listens for it any more. What was said by now stands there.
    func stop() {
        guard isBusy else { return }
        hearing?.cancel()
        over()
    }

    /// The app goes to the back, or this window of it: what was said by then is written out meanwhile.
    func leaves() {
        guard isBusy else { return }
        if awake == nil { awake = Awake() }
        finish()
    }

    /// The words that were taken back stand there again.
    func again(_ words: String) {
        note = nil
        guard !isBusy, let field else { return }
        var landing = SpokenLanding(field.spoken)
        if let next = landing.put(words, language: "", in: field.spoken) { field.says(next, for: card) }
    }

    /// Its field is in sight, or no longer. Out of sight nobody is heard; one that is made anew, as
    /// while a phone is folded or turned, goes on.
    func isSeen(_ seen: Bool) {
        self.seen += seen ? 1 : -1
        guard self.seen <= 0, isBusy else { return }
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            if let self, self.seen <= 0 { finish() }
        }
    }
}

/// How loud it is, as bars, the newest at the end: one for each twentieth of a second.
@MainActor @Observable
final class TalkBars {
    static let most = 60
    private static let each = Duration.milliseconds(50)
    private(set) var all = [Float](repeating: 0, count: most)
    @ObservationIgnored private var last: ContinuousClock.Instant?
    @ObservationIgnored private var level: Float = 0

    func clear() {
        (last, level) = (nil, 0)
        all = [Float](repeating: 0, count: Self.most)
    }

    func hear(_ loud: Float, at now: ContinuousClock.Instant = .now) {
        let raw = loud.isFinite ? min(max(loud, 0), 1) : 0
        level += (raw - level) * (raw > level ? 0.58 : 0.2)
        if let last, now - last < Self.each { return }
        last = now
        all = all.dropFirst() + [level]
    }
}

/// How loud the microphone is over the noise of its room, which it learns as it goes: from 0 to 1.
/// As a window reads it (`app/voice/words.rs`).
struct TalkLevel {
    private var noise: Float = 0.008

    /// `loud`: the root of the mean square of a moment's sound.
    mutating func of(_ loud: Float) -> Float {
        let loud = loud.isFinite ? min(max(loud, 0), 1) : 0
        // The room's noise is learned while it is quiet.
        if loud < noise * 2.5 { noise = noise * 0.96 + loud * 0.04 }
        return min(max((loud - noise) / 0.16, 0), 1)
    }
}
