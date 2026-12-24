import MoonshipBridge
import SwiftUI

// Agents asleep. Their computer puts them to sleep and wakes them, and tells
// with each agent how it stands (`Sleep`). Here is what this phone offers for
// them, what it asks where one would lose something by it, and what it says
// came of it.

/// What can be done now with some agents.
enum SleepOffer: Equatable {
    /// These can be put to sleep. One `alone` is asked about where it would
    /// lose something; of several such a one stays awake.
    case put([TerminalID], alone: Bool)
    case wake([TerminalID])
    /// None of them can now: why the first cannot, in its computer's words.
    case not(String)
    /// They are on their way back already.
    case wakes

    /// None where none of them can ever be put to sleep.
    init?(_ agents: [Facts]) {
        let known = agents.filter { $0.sleep != .untold }
        guard !known.isEmpty else { return nil }
        let can = known.filter { $0.sleep == .can }.map(\.id)
        let asleep = known.filter { $0.sleep == .asleep || $0.sleep == .notWoken }.map(\.id)
        if !can.isEmpty {
            self = .put(can, alone: known.count == 1)
        } else if !asleep.isEmpty {
            self = .wake(asleep)
        } else if let first = known.first(where: { $0.sleep == .notNow }) {
            self = .not(first.sleepSays)
        } else {
            self = .wakes
        }
    }
}

extension Facts {
    /// What the row of one that sleeps, wakes or did not wake says.
    func sleepLine(_ words: ChatWords = .shared) -> String {
        let said = (sleepSays.split(whereSeparator: \.isNewline).first.map(String.init) ?? "")
            .trimmingCharacters(in: .whitespaces)
        switch sleep {
        case .waking: return String(localized: "Waking…")
        case .notWoken: return String(localized: "It did not wake: \(words.local(said))")
        default: return said.isEmpty ? String(localized: "Asleep") : String(localized: "Asleep · \(said)")
        }
    }
}

/// Says something for a moment where it was asked for; where it `lasts`, until
/// what this gives back is called.
typealias SleepVoice = @MainActor (_ words: String, _ lasts: Bool, _ undo: (() -> Void)?) -> () -> Void

/// "Put to Sleep", or "Wake" where they sleep, last in the part of a menu that
/// stands over what closes or takes away. What cannot be done now is off, with
/// why under it; where it never can there is no row.
struct SleepItem: View {
    let host: Computer
    let terminals: [TerminalID]
    /// VoiceOver's actions have no words under them: what is off is not there.
    var flat = false
    let say: SleepVoice

    var body: some View {
        if let offer = host.sleeping.offer(terminals) {
            Offered(offer: offer, host: host, flat: flat, say: say).equatable()
        }
    }

    /// Kept apart from what else is told of the agents, as an open menu closes
    /// when it is built anew.
    private struct Offered: View, Equatable {
        let offer: SleepOffer
        let host: Computer
        let flat: Bool
        let say: SleepVoice
        @Environment(Fleet.self) private var fleet

        nonisolated static func == (a: Self, b: Self) -> Bool {
            a.offer == b.offer && a.host === b.host && a.flat == b.flat
        }

        var body: some View {
            switch offer {
            case .put: row("Put to Sleep", "moon.zzz", id: "agent-sleep")
            case .not(let why): row("Put to Sleep", "moon.zzz", id: "agent-sleep", off: ChatWords.local(why))
            case .wake: row("Wake", "sun.max", id: "agent-wake")
            case .wakes: row("Wake", "sun.max", id: "agent-wake", off: String(localized: "Waking…"))
            }
        }

        @ViewBuilder private func row(
            _ name: LocalizedStringKey, _ sign: String, id: String, off: String? = nil
        ) -> some View {
            if off == nil || !flat {
                Button {
                    host.sleeping.act(offer, in: fleet, say: say)
                } label: {
                    Label(name, systemImage: sign)
                    if let off { Text(verbatim: off) }
                }
                .disabled(off != nil)
                .accessibilityIdentifier(id)
            }
        }
    }
}

/// "Put Quiet Agents to Sleep", for a whole computer: there where its Moonship
/// knows sleep and is reached, and off while none is quiet.
struct QuietSleepItem: View {
    let host: Computer
    let say: SleepVoice
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let quiet = host.sleeping.quiet(in: fleet) {
            Button("Put Quiet Agents to Sleep", systemImage: "moon.zzz") {
                host.sleeping.put(quiet, alone: false, in: fleet, say: say)
            }
            .disabled(quiet.isEmpty)
            .accessibilityIdentifier("computer-sleep")
        }
    }
}

/// What came of it, as the person is told. `undo` are the ones that sleep now,
/// which a press wakes again.
struct SleepNews: Equatable {
    let said: String
    var undo = [TerminalID]()

    /// The computer's reasons that are told of several too, for somebody has
    /// to do something about it.
    private static let told = [
        "There is no room to keep its screen. It stays awake.", "There was no time left for it. It stays awake.",
    ]

    /// What is said after the rest, of several.
    static func after(_ told: SleepTold, alone: Bool) -> String? {
        alone ? nil : Self.told.first(where: told.stays.values.contains).map { ChatWords.local($0) }
    }

    /// Of one `alone` it is said why it stays awake; of several only how many
    /// do, as they would lose something: the list shows who began to work.
    init(_ told: SleepTold, alone: Bool, names: [TerminalID: String], words: ChatWords = .shared) {
        let slept = told.slept.keys.sorted()
        let count = told.asks.count
        let stay: String? =
            switch count {
            case 0: nil
            case 1: String(localized: "1 stays awake, because something would be lost.")
            default: String(localized: "\(count) stay awake, because something would be lost.")
            }
        guard let first = slept.first else {
            if alone, let why = told.stays.values.first {
                said = Self.why(why, words)
            } else {
                said = stay ?? String(localized: "No quiet agent here can be put to sleep.")
            }
            return
        }
        let who =
            slept.count == 1
            ? String(localized: "“\(names[first] ?? "")” is asleep.")
            : String(localized: "\(slept.count) agents are asleep.")
        let freed = Self.memory(told.slept.values.reduce(0, +)).map { String(localized: "About \($0) is free again.") }
        said = [who, freed, stay].compactMap { $0 }.joined(separator: " ")
        undo = slept
    }

    /// Why one stays awake, as a sentence: a menu's row has two words for it.
    private static func why(_ why: String, _ words: ChatWords) -> String {
        switch why {
        case "Working": String(localized: "It is working.")
        case "Asks You": String(localized: "It asks you something.")
        case "Stopped": String(localized: "It is stopped with Ctrl-Z.")
        case "Goes On Later": String(localized: "It goes on by itself later.")
        case "Has a Helper": String(localized: "It has a Helper.")
        case "Waking…": String(localized: "It is waking.")
        default: words.local(why)
        }
    }

    /// So much memory as a person reads it, by 1024 as the systems count it:
    /// "640 MB", "1.8 GB". None of so little that it is not worth a word.
    static func memory(_ bytes: UInt64, locale: Locale = .current) -> String? {
        let mb = Double(bytes) / 1_048_576
        guard mb >= 50 else { return nil }
        let tens = Int((mb / 10).rounded()) * 10
        if tens < 1000 { return "\(tens) MB" }
        let gb = (mb / 1024).formatted(.number.precision(.fractionLength(0...1)).grouping(.never).locale(locale))
        return "\(gb) GB"
    }
}

extension Lost {
    /// What the question says is lost, of the agent called `name`.
    func line(_ name: String) -> String {
        switch kind {
        case .typed: return String(localized: "What you typed in “\(name)” and did not send is lost.")
        case .runs:
            let all = names.map(ReviewSource.visible)
            guard let last = all.last else {
                return count > 1
                    ? String(localized: "\(count) commands it started are still running, and end.")
                    : String(localized: "A command it started is still running, and ends.")
            }
            if all.count == 1 { return String(localized: "\(last) is still running, and ends.") }
            let who =
                all.count < 4
                ? String(localized: "\(all.dropLast().joined(separator: ", ")) and \(last)")
                : String(localized: "\(all.prefix(2).joined(separator: ", ")) and \(all.count - 2) more")
            return String(localized: "\(who) are still running, and end.")
        case .loop: return String(localized: "Its loop ends. Type /loop again once it is awake.")
        case .later: return String(localized: "Its task for later does not run while it sleeps.")
        case .words:
            let words = ReviewSource.visible(names.joined(separator: " "))
            return String(localized: "It comes back without “\(words)”, which it was started with.")
        case .unseen:
            return String(localized: "Moonship cannot see whether something is typed there and not sent.")
        case .mode:
            return String(
                localized: "Moonship cannot see how it is set now. It comes back as it was started, and asks before it acts.")
        }
    }
}

/// An agent would lose `lost` if it were put to sleep: all that was found
/// until now, each of which the person is told once.
struct Losing: Identifiable {
    let id = UUID()
    let host: Computer
    let terminal: TerminalID
    let name: String
    let lost: [Lost]
    let say: SleepVoice
}

/// Asks before an agent loses something by its sleep: what that is, and
/// nothing else.
struct LosingQuestion: ViewModifier {
    /// Nothing else is shown over the window.
    let ready: Bool
    @Environment(Fleet.self) private var fleet

    func body(content: Content) -> some View {
        let asked = ready ? fleet.losing : nil
        content.askInMiddle(
            Text("Put “\(asked?.name ?? "")” to Sleep?"),
            item: Binding(get: { asked }, set: { fleet.losing = $0 }),
            message: asked.map { ask in Text(verbatim: ask.lost.map { $0.line(ask.name) }.joined(separator: "\n")) }
        ) { ask in
            Button("Put to Sleep", role: .destructive) {
                ask.host.sleeping.put([ask.terminal], alone: true, in: fleet, lost: ask.lost, say: ask.say)
            }
            .accessibilityIdentifier("sleep-put")
        }
    }
}

/// Puts agents of one computer to sleep and wakes them.
@MainActor final class SleepBook {
    private unowned let host: Computer
    /// Who was said to sleep last, and what takes that away: it is no longer
    /// so once none of them does.
    private var said: (ids: [TerminalID], began: Bool, away: () -> Void)?

    init(_ host: Computer) { self.host = host }

    /// None while the computer is away.
    func offer(_ terminals: [TerminalID]) -> SleepOffer? {
        guard host.canInteract else { return nil }
        return SleepOffer(terminals.filter { host.terminals[$0]?.isClosing == false }.compactMap { host.facts[$0] })
    }

    /// Its agents that can be put to sleep, but the one in front, which stands
    /// beside the list: somebody is about to say something to it. None where
    /// its Moonship knows no sleep, or is away.
    func quiet(in fleet: Fleet) -> [TerminalID]? {
        guard host.canInteract else { return nil }
        let known = host.terminals.values.filter { !$0.isClosing && $0.facts.sleep != .untold }
        guard !known.isEmpty else { return nil }
        let front = fleet.current === host && fleet.showsDetail ? host.selected : nil
        return known.filter { $0.facts.sleep == .can && $0.id != front }.map(\.id).sorted()
    }

    func act(_ offer: SleepOffer, in fleet: Fleet, say: @escaping SleepVoice) {
        switch offer {
        case .put(let ids, let alone): put(ids, alone: alone, in: fleet, say: say)
        case .wake(let ids): wake(ids, say: say)
        case .not, .wakes: break
        }
    }

    /// Puts agents to sleep. Of one `alone` that would lose something the
    /// person is asked first; `lost` is what they were told of.
    func put(
        _ ids: [TerminalID], alone: Bool, in fleet: Fleet, lost: [Lost] = [], say: @escaping SleepVoice
    ) {
        guard let first = ids.first else { return }
        guard host.canInteract, let bridge = host.bridge else {
            _ = say(String(localized: "Connect to the computer first."), false, nil)
            return
        }
        let names = Dictionary(uniqueKeysWithValues: Set(ids).map { ($0, name($0)) })
        let place = Place(fleet)
        let slow = Slow(say) {
            ids.count == 1
                ? String(localized: "Putting “\(names[first] ?? "")” to sleep…")
                : String(localized: "Putting \(ids.count) agents to sleep…")
        }
        Task { [weak host] in
            let told: SleepTold
            do {
                told = try await bridge.sleep(ids, knowing: Set(lost.map(\.kind)))
                slow.over()
            } catch {
                slow.over()
                _ = say(Self.refusal(error), false, nil)
                return
            }
            guard let host else { return }
            // Who went on to something else meanwhile is told that it stays
            // awake, and not asked there.
            if alone, told.slept.isEmpty, let more = told.asks[first], place == Place(fleet), fleet.losing == nil {
                fleet.losing = Losing(
                    host: host, terminal: first, name: names[first] ?? "", lost: lost + more, say: say)
                return
            }
            let news = SleepNews(told, alone: alone, names: names)
            tell(news, say)
            if let why = SleepNews.after(told, alone: alone) {
                try? await Task.sleep(for: news.undo.isEmpty ? NoticeLine.shown : NoticeLine.undone)
                _ = say(why, false, nil)
            }
        }
    }

    /// Wakes agents. That they wake shows at once, before their computer says
    /// so. What goes wrong is told by `say`, else as the computer's notice.
    func wake(_ ids: [TerminalID], say: SleepVoice? = nil) {
        let called = ids.filter { host.facts[$0]?.sleep != .waking }
        guard !called.isEmpty else { return }
        let fail: @MainActor (String) -> Void = { [weak host] words in
            if let say { _ = say(words, false, nil) } else { host?.notice = words }
        }
        guard host.canInteract, let bridge = host.bridge else {
            fail(String(localized: "Connect to the computer first."))
            return
        }
        // One that woke meanwhile stays as it is.
        let slept = called.compactMap { host.facts[$0] }.filter { $0.sleep == .asleep || $0.sleep == .notWoken }
        for facts in slept {
            var now = facts
            (now.sleep, now.sleepSays) = (.waking, "")
            host.facts[facts.id] = now
        }
        heard()
        Task { [weak host] in
            do {
                try await bridge.wake(called)
            } catch {
                // They sleep as they did, unless their computer told
                // something else meanwhile.
                for facts in slept where host?.facts[facts.id]?.sleep == .waking { host?.facts[facts.id] = facts }
                fail(Self.refusal(error))
            }
        }
    }

    /// Something was told of this computer's agents: that some sleep is no
    /// longer said once none of them does. It may be said a moment before
    /// their computer tells so.
    func heard() {
        guard let now = said else { return }
        if now.ids.contains(where: { host.facts[$0]?.sleep == .asleep }) {
            said?.began = true
        } else if now.began {
            said = nil
            now.away()
        }
    }

    private func tell(_ news: SleepNews, _ say: @escaping SleepVoice) {
        guard !news.undo.isEmpty else {
            _ = say(news.said, false, nil)
            return
        }
        let away = say(news.said, false) { [weak self] in self?.wake(news.undo, say: say) }
        said = (news.undo, false, away)
        heard()
    }

    /// The name on its tab.
    private func name(_ id: TerminalID) -> String {
        let facts = host.facts[id] ?? Facts(id: id)
        return ReviewSource.visible(
            TabNames.title(facts.displayName, folder: host.terminals[id]?.workspaceFolder ?? facts.folder))
    }

    private static func refusal(_ error: any Error) -> String {
        if case BridgeFailure.remote(let words) = error { return ChatWords.sentences(words) }
        return String(localized: "The computer did not answer. Try again.")
    }

    /// Says what goes on once it has gone on for longer than a moment.
    @MainActor private final class Slow {
        private var away: (() -> Void)?
        private var wait: Task<Void, Never>?

        init(_ say: @escaping SleepVoice, _ words: @escaping @MainActor () -> String) {
            wait = Task { [weak self] in
                try? await Task.sleep(for: .milliseconds(500))
                if !Task.isCancelled { self?.away = say(words(), true, nil) }
            }
        }

        func over() {
            wait?.cancel()
            away?()
            away = nil
        }
    }

    /// What the person has in front.
    private struct Place: Equatable {
        let tab: HomeTab
        let computer: UUID?
        let terminal: TerminalID?
        let work: Bool
        let pages: Int
        let panel: Bool

        @MainActor init(_ fleet: Fleet) {
            tab = fleet.homeTab
            computer = fleet.current?.id
            terminal = fleet.current?.selected
            work = fleet.showsDetail
            pages = fleet.openPages.count
            panel = fleet.panel != nil
        }
    }
}

extension Fleet {
    /// Says what came of an agent's sleep in its session.
    func sleepVoice(in terminal: Terminal) -> SleepVoice {
        { [weak self, weak terminal] words, lasts, undo in
            guard let self, let terminal else { return {} }
            return say(words, in: terminal, lasts: lasts, undo: undo)
        }
    }
}

extension Terminal {
    /// How much is still seen of the last screen of an agent that sleeps.
    static let sleeps: CGFloat = 0.45
}

/// Over the keys: that the agent sleeps, with the way to wake it; that it
/// wakes; or why it did not.
struct SleepLine: View {
    let host: Computer
    let terminal: Terminal

    var body: some View {
        let facts = terminal.facts
        let wake = { host.sleeping.wake([terminal.id]) }
        Group {
            switch facts.sleep {
            case .waking: NetLine(.waking, text: Text("Waking…"), textID: "sleep-line")
            case .notWoken:
                NetLine(
                    .failed, text: Text(verbatim: facts.sleepLine()), textID: "sleep-line",
                    actionTitle: Text("Try Again"), actionID: "sleep-wake", action: wake)
            default:
                NetLine(
                    .asleep, text: Text("Asleep").accessibilityLabel(Text("Asleep. Press Return to wake it.")),
                    textID: "sleep-line", actionTitle: Text("Wake"), actionID: "sleep-wake", action: wake)
            }
        }
        .lights(terminal.stirred) {
            facts.sleep == .asleep ? String(localized: "Asleep. Press Return to wake it.") : facts.sleepLine()
        }
    }
}

/// What a key, or whatever else is written to a Terminal, says to an agent
/// that sleeps there.
enum SleepersKey: Equatable {
    /// Alone and not held down since before: it wakes the agent.
    case `return`
    case other
    /// A key that goes up again, or goes on being held, is told of by some
    /// programs' wish.
    case letGo

    /// By what the screen makes of the key: a program can have had its keys
    /// told by their numbers, with what was held beside them and whether they
    /// went down.
    init(_ data: Data) {
        let text = String(decoding: data, as: UTF8.self)
        if text == "\r" || text == "\n" {
            self = .return
            return
        }
        let keys = text.matches(of: /\u{1b}\[(\d*)[\d:]*(?:;(\d*)(?::(\d+))?)?[\d:;]*([A-Za-z~])/)
        guard !keys.isEmpty, keys.reduce(0, { $0 + $1.output.0.utf8.count }) == text.utf8.count else {
            self = .other
            return
        }
        guard let down = keys.first(where: { $0.output.3 != "2" && $0.output.3 != "3" }) else {
            self = .letGo
            return
        }
        let (_, code, held, _, end) = down.output
        // What is locked, as Caps Lock is, is not held. The numbers' block has
        // a Return of its own.
        let alone = ((held.flatMap { Int($0) } ?? 1) - 1) & 0x3f == 0
        self = end == "u" && (code == "13" || code == "57414") && alone ? .return : .other
    }
}
