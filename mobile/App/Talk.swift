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
    /// Who hears cannot keep up: the words come later, most of them at the end.
    case late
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
    /// Who hears says itself why it does not.
    case said(String)
    /// It broke off for a reason of its own.
    case other
}

/// One who hears what a person says.
@MainActor protocol Ear {
    /// Listens in the language of the tag `language`; `names` are written as they are here, where
    /// they are heard. Where something was `said` before, it hears that, and no microphone.
    func listen(
        _ language: String, names: [String], said: KeptSound?, tell: @escaping @MainActor (Heard) -> Void
    ) -> any Hearing
    /// So long its last words may take after it was stopped.
    var late: Duration { get }
    /// Its words come only once all is said.
    var isLate: Bool { get }
}

extension Ear {
    var late: Duration { Talk.late }
    var isLate: Bool { false }
}

/// What is being heard.
@MainActor protocol Hearing: AnyObject {
    /// Nothing more is said: the last words come, and then that it ended.
    func finish()
    /// Nothing of it is wanted any more.
    func cancel()
    /// All that was said, as sound, where that is kept until its words are there.
    var said: KeptSound? { get }
    /// All of it is in this language: whether it goes by that, as nothing of it was heard yet.
    func speaks(_ language: String) -> Bool
    /// So long the last words may take now, where that is another time than its ear's: it may have yet to
    /// begin.
    var late: Duration? { get }
}

extension Hearing {
    var said: KeptSound? { nil }
    var late: Duration? { nil }
    func speaks(_ language: String) -> Bool { false }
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
    /// The computer that is to hear is not connected: the phone hears meanwhile.
    case instead(String)

    /// How long it stands there.
    var stays: Duration {
        switch self {
        case .nothing: .seconds(2.5)
        case .dropped, .instead: .seconds(10)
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
    /// Its words come once it was stopped, not while one talks.
    private(set) var isLate = false
    /// What was said is kept as sound, for nobody wrote it out: it can be heard once more.
    private(set) var keeps = false
    var note: TalkNote? {
        didSet {
            fading?.cancel()
            guard let note else { return forget() }
            // What is kept stands there until something is done with it.
            if keeps, case .trouble = note { return }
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
    /// It, and where its words belong.
    private typealias Kept = (said: KeptSound, landing: SpokenLanding?)
    @ObservationIgnored private var kept: Kept?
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
    /// How many views of its field are in sight, and whether their window was put to the back.
    @ObservationIgnored private var seen = 0
    @ObservationIgnored private var away = false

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
        LitScreen.keep(self, false)
        awake?.end()
    }

    /// The microphone was pressed: `find` says who hears, and in which language. Where the person has
    /// to say so first, `asks` asks them. `again`: what was said and nobody wrote out is heard once more.
    func begin(
        names: [String] = [], again: Bool = false, _ find: @escaping @MainActor () async -> Ears.Found,
        asks: @escaping @MainActor () -> Void
    ) {
        guard !isBusy, let field else { return }
        let kept = again ? kept : nil
        if kept == nil { card = field.card }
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
            // The app was left before the microphone was on.
            guard kept != nil || !away && UIApplication.shared.applicationState != .background else { return over() }
            switch found {
            case .ear(let ear, let language, let instead):
                start(ear, language, names, kept)
                if let instead, isBusy { note = .instead(instead) }
            case .trouble(let why): end(.trouble(why), kept)
            case .asks:
                if kept == nil { over() } else { end(.trouble(.language), kept) }
                asks()
            }
        }
    }

    /// Listens by `ear` in `language`. What listened elsewhere ends, and has its words.
    func start(_ ear: any Ear, _ language: String, names: [String] = []) {
        card = field?.card
        start(ear, language, names, nil)
    }

    private func start(_ ear: any Ear, _ language: String, _ names: [String], _ kept: Kept?) {
        guard hearing == nil, let field else { return }
        if let other = Self.now, other !== self { other.finish() }
        // It would hear that, too.
        AloudReading.ends()
        Self.now = self
        note = nil
        landing = kept?.landing ?? SpokenLanding(field.spoken)
        since = .now
        bars.clear()
        // Nobody touches the screen while they talk.
        LitScreen.keep(self, true)
        // Behind another app, or the lock, nothing is heard: what was said by then is written out.
        leaving = NotificationCenter.default.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.leaves() }
        }
        listen(ear, language, names, kept?.said)
        // Nobody talks: the words are all that is waited for.
        if kept != nil, isBusy, phase != .ends { ends() }
    }

    private func listen(_ ear: any Ear, _ language: String, _ names: [String], _ said: KeptSound? = nil) {
        (self.ear, self.language, self.names, isLate) = (ear, language, names, ear.isLate)
        phase = .begins
        turn += 1
        let mine = turn
        hearing = ear.listen(language, names: names, said: said) { [weak self] heard in
            if let self, mine == turn { hear(heard) }
        }
    }

    /// From here on it is another language: what was said until now stays.
    func speak(_ language: String, by other: (any Ear)? = nil) {
        guard let ear = other ?? ear, let field, isBusy, phase != .ends, language != self.language else { return }
        if hearing?.speaks(language) == true {
            self.language = language
            return
        }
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
            if phase == .ends { waits() }
        case .level(let level): bars.hear(level)
        case .late: isLate = true
        case .ended: end(landing?.any == true ? nil : .nothing)
        case .failed(let why): fail(why)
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
        if phase != .ends { ends() }
    }

    private func ends() {
        phase = .ends
        let mine = turn
        hearing?.finish()
        guard isBusy, turn == mine else { return }
        waits()
    }

    /// Whoever hears may never answer: what stands there by then is what was said. As long as words
    /// come it is at work.
    private func waits() {
        let mine = turn
        waiting?.cancel()
        waiting = Task { [weak self, late = hearing?.late ?? ear?.late ?? Self.late] in
            try? await Task.sleep(for: late)
            guard !Task.isCancelled, let self, turn == mine else { return }
            if hearing?.said != nil { return fail(.other) }
            hearing?.cancel()
            end(landing?.any == true ? nil : .nothing)
        }
    }

    /// Nothing of what was said is lost: what stands there stays, and who recorded it has its sound.
    private func fail(_ why: TalkTrouble) {
        let left = hearing?.said.map { (said: $0, landing: landing) }
        hearing?.cancel()
        end(.trouble(why), left)
    }

    private func forget() {
        kept = nil
        if keeps { keeps = false }
    }

    private func end(_ note: TalkNote?, _ left: Kept? = nil) {
        let last = then
        let holds = ChatAsk.words(field?.spoken.text ?? "") != nil
        over()
        // With nothing said, what was written there before goes.
        if let last, note == nil || note == .nothing && (holds || last.silent) { return last.act() }
        if let left { (kept, keeps) = (left, true) }
        self.note = note
    }

    private func over() {
        turn += 1
        waiting?.cancel()
        (waiting, then, hearing, landing, sends, phase) = (nil, nil, nil, nil, false, .idle)
        if let leaving { NotificationCenter.default.removeObserver(leaving) }
        leaving = nil
        LitScreen.keep(self, false)
        awake?.end()
        awake = nil
        if Self.now === self { Self.now = nil }
    }

    /// What was said since it began is taken back; it can be brought again.
    func drop() {
        guard isBusy else { return }
        let said = hearing?.said
        hearing?.cancel()
        let back = field.flatMap { landing?.back(from: $0.spoken) }
        over()
        note = nil
        if let back, let field {
            field.says(back.field, for: card)
            note = .dropped(back.words)
        } else if let said, said.isLong {
            // Nothing of it was written out yet: it is there as sound.
            (kept, keeps) = ((said, nil), true)
            note = .dropped("")
        }
    }

    /// Its field goes for good: nobody listens for it any more. What was said by now stands there.
    func stop() {
        guard isBusy else { return }
        hearing?.cancel()
        over()
    }

    /// The app goes to the back, or this window of it: what was said by then is written out meanwhile.
    private func leaves() {
        guard isBusy else { return }
        if awake == nil { awake = Awake() }
        finish()
    }

    /// Its window is in the back, or is not any more.
    func isAway(_ away: Bool) {
        self.away = away
        if away { leaves() }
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
