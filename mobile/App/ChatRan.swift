import MoonshipBridge
import SwiftUI

/// What ran in a finished turn and how it ended, as its computer read it off
/// the turn's steps (`ran`): the words of the button under the answer, and
/// the rows of What Ran, which that button opens. A turn that tells nothing
/// has none, as every turn of an older computer: that is not "No tests ran".
/// Of a word this app does not know it says less, never that something passed.
struct ChatRan {
    private let turn: ChatItem
    private let ran: ChatValue
    private let bundle: Bundle

    init?(_ turn: ChatItem, bundle: Bundle = .main) {
        guard Self.told(turn), let ran = turn["ran"] else { return nil }
        (self.turn, self.ran, self.bundle) = (turn, ran, bundle)
    }

    /// Whether a turn tells anything of what ran in it.
    static func told(_ turn: ChatItem) -> Bool { turn["ran"]?["line"]?.string?.isEmpty == false }

    /// The sign before what is said. Red and amber are on it alone: the words
    /// beside it keep the ink of any other.
    enum Sign {
        case passed, failed
        /// It says nothing of the files as they are now: they changed after
        /// it, or it met no test.
        case before
        case running
        /// It did not come to an end, or never ran.
        case unfinished
        case unknown
        case commands, pictures, recording
        /// What a person allowed, and what they did not.
        case allowed, refused

        /// None for what still runs: a ring turns there.
        var symbol: String? {
            switch self {
            case .passed: "checkmark.circle"
            case .failed: "xmark.circle"
            case .before: "clock"
            case .running: nil
            case .unfinished: "minus.circle"
            case .unknown: "questionmark.circle"
            case .commands: "apple.terminal"
            case .pictures: "photo"
            case .recording: "play.rectangle"
            case .allowed: "checkmark"
            case .refused: "xmark"
            }
        }

        var ink: Color {
            switch self {
            case .passed: Ink.done
            case .failed: Ink.failed
            case .before: Ink.waiting
            default: Ink.secondary
            }
        }
    }

    /// How many of something is told, where it is.
    private static func count(_ told: ChatValue?) -> Int? {
        told?.number.flatMap { $0.isFinite && $0 >= 0 ? Int(exactly: $0.rounded(.down)) : nil }
    }
    private func count(_ name: String) -> Int? { Self.count(ran[name]) }

    /// How many it was of more: "1", and in Turkish with the ending that says
    /// so, as the number is read: "1’i", "3’ü", "40’ı".
    static func outOf(_ number: Int, bundle: Bundle = .main) -> String {
        guard BranchWords.turkish(bundle) else { return number.formatted() }
        let ending =
            if number == 0 {
                "ı"
            } else if number % 10 != 0 {
                ["", "i", "si", "ü", "ü", "i", "sı", "si", "i", "u"][number % 10]
            } else if number % 100 != 0 {
                ["", "u", "si", "u", "ı", "si", "ı", "i", "i", "ı"][number / 10 % 10]
            } else if number % 1000 != 0 {
                "ü"
            } else {
                number % 1_000_000 != 0 ? "i" : "u"
            }
        return number.formatted() + "’" + ending
    }
}

// MARK: The button's words

extension ChatRan {
    struct Line: Equatable {
        let sign: Sign
        let words: String
        /// Where there is no room for those.
        let short: String
        /// Something is wrong with it, or not known: whole, on a line of its own.
        var alone = false
    }

    /// What it speaks of, as a sentence begins with it.
    private var subject: String? {
        switch ran["about"]?.string {
        case "tests": String(localized: "Tests", bundle: bundle)
        case "build": String(localized: "Build", bundle: bundle)
        case "types": String(localized: "Type check", bundle: bundle)
        case "lint": String(localized: "Lint", bundle: bundle)
        case "format": String(localized: "Format check", bundle: bundle)
        case "checks": String(localized: "Checks", bundle: bundle)
        default: nil
        }
    }

    /// The same as a name alone, for what passed.
    private var name: String? {
        switch ran["about"]?.string {
        case "types": String(localized: "ran.types", defaultValue: "Types", bundle: bundle)
        case "format": String(localized: "Format", bundle: bundle)
        default: subject
        }
    }

    var line: Line {
        if let said { return said }
        let title = String(localized: "What Ran", bundle: bundle)
        return Line(sign: .commands, words: title, short: title)
    }

    /// None where a word of it is not known, or misses what it needs.
    private var said: Line? {
        func alone(_ sign: Sign, _ words: String) -> Line { Line(sign: sign, words: words, short: words, alone: true) }
        let n = count("n")
        switch ran["line"]?.string {
        case "failed":
            guard let subject else { return nil }
            if ran["about"]?.string == "tests", let n, let of = count("of") {
                return alone(
                    .failed, String(localized: "\(Self.outOf(n, bundle: bundle)) of \(of) tests failed", bundle: bundle)
                )
            }
            return alone(.failed, String(localized: "\(subject) failed", bundle: bundle))
        case "stale":
            guard let subject else { return nil }
            switch ran["was"]?.string {
            case "failed":
                return alone(.before, String(localized: "\(subject) failed before the last change", bundle: bundle))
            case "passed":
                return alone(.before, String(localized: "\(subject) passed before the last change", bundle: bundle))
            default: return nil
            }
        case "running":
            return subject.map {
                Line(
                    sign: .running, words: String(localized: "\($0) still running", bundle: bundle),
                    short: String(localized: "\($0) running", bundle: bundle))
            }
        case "then":
            guard let subject, let then = Self.plain(ran["then"]) else { return nil }
            return alone(.before, String(localized: "\(subject) passed, then \(then) ran", bundle: bundle))
        case "none":
            return Line(
                sign: .before, words: String(localized: "0 tests ran", bundle: bundle),
                short: String(localized: "0 tests", bundle: bundle))
        case "unfinished":
            return subject.map { alone(.unfinished, String(localized: "\($0) did not finish", bundle: bundle)) }
        case "unknown":
            return subject.map { alone(.unknown, String(localized: "\($0) ran, result not known", bundle: bundle)) }
        case "passed":
            guard let subject, let name else { return nil }
            if ran["about"]?.string == "tests", let n {
                return n == 1
                    ? Line(
                        sign: .passed, words: String(localized: "1 test passed", bundle: bundle),
                        short: String(localized: "1 test", bundle: bundle))
                    : Line(
                        sign: .passed, words: String(localized: "\(n) tests passed", bundle: bundle),
                        short: String(localized: "\(n) tests", bundle: bundle))
            }
            return Line(sign: .passed, words: String(localized: "\(subject) passed", bundle: bundle), short: name)
        case "untested":
            return Line(
                sign: .unfinished, words: String(localized: "No tests ran", bundle: bundle),
                short: String(localized: "No tests", bundle: bundle))
        case "commands":
            return n.map {
                Line(
                    sign: .commands,
                    words: $0 == 1
                        ? String(localized: "Ran 1 command", bundle: bundle)
                        : String(localized: "Ran \($0) commands", bundle: bundle),
                    short: commands($0))
            }
        case "pictures": return seen
        case "answers": return answered
        default: return nil
        }
    }

    private func commands(_ n: Int) -> String {
        n == 1 ? String(localized: "1 command", bundle: bundle) : String(localized: "\(n) commands", bundle: bundle)
    }

    /// "3 pictures, 1 recording"; short, the first of them.
    private var seen: Line? {
        let pictures = count("pictures") ?? 0
        let clips = ran["clips"]?.array?.count ?? 0
        var all = [String]()
        if pictures > 0 {
            all.append(
                pictures == 1
                    ? String(localized: "1 picture", bundle: bundle)
                    : String(localized: "\(pictures) pictures", bundle: bundle))
        }
        if clips > 0 {
            all.append(
                clips == 1
                    ? String(localized: "1 recording", bundle: bundle)
                    : String(localized: "\(clips) recordings", bundle: bundle))
        }
        return all.first.map { Line(sign: .pictures, words: all.joined(separator: ", "), short: $0) }
    }

    private var answered: Line? {
        let yes = count("allowed") ?? 0
        let no = count("refused") ?? 0
        let words: String
        switch (yes > 0, no > 0) {
        case (true, true): words = String(localized: "\(yes) allowed, \(no) not", bundle: bundle)
        case (true, false): words = String(localized: "\(yes) allowed", bundle: bundle)
        case (false, true): words = String(localized: "\(no) not allowed", bundle: bundle)
        case (false, false): return nil
        }
        return Line(sign: .allowed, words: words, short: words)
    }

    /// A command, a name or a path as it was told, on one line and with
    /// nothing hidden in it; none where there is none.
    private static func plain(_ told: ChatValue?) -> String? {
        let words = ChatVisible.text((told?.string ?? "").replacing("\n", with: " "))
        return words.isEmpty ? nil : words
    }
}

// MARK: The rows of What Ran

extension ChatRan {
    /// A run of tests, a build or a check, and how it ended.
    struct Run: Hashable, Identifiable {
        /// Its step and its command: one step may hold several.
        let id: String
        let step: String
        /// Its command; of one in one of several repositories without the
        /// `cd` that leads there.
        let what: String
        /// The command as it was typed.
        let typed: String
        /// The repository it was in, where the work has several.
        let place: Place?
        let sign: Sign
        /// "96 passed · 8 s".
        let ended: String
        /// Since when it runs, where it still does.
        let began: Double?
        /// What more there is to know of it, in sentences.
        let more: String

        struct Place: Hashable {
            /// "in web", in Turkish "web".
            let words: String
            /// The same after the command, in Turkish "· web".
            let after: String
        }

        /// How it ended, or for how long it runs by now.
        func ended(at now: Date, bundle: Bundle = .main) -> String {
            began.flatMap { ChatTime.since($0, at: now, bundle: bundle) }.map { ended + " · " + $0 } ?? ended
        }
    }

    enum Row: Identifiable, Equatable {
        /// Nothing tested what was changed.
        case untested
        case run(Run)
        /// Those with no row of their own, and how many of them failed: they
        /// are in the turn.
        case rest(id: String, words: String, failed: String?)
        case pictures([ChatPicture])
        /// A recording on the computer: its name, how large it is, and where.
        case clip(id: String, name: String, size: String?, path: String)
        /// With why the agent had asked, where its card is here.
        case answer(id: String, sign: Sign, words: String, who: String?, why: String? = nil)
        case note(id: String, words: String)

        var id: String {
            switch self {
            case .untested: "untested"
            case .run(let run): "run-" + run.id
            case .pictures: "pictures"
            case .rest(let id, _, _), .clip(let id, _, _, _), .answer(let id, _, _, _, _), .note(let id, _): id
            }
        }
    }

    /// `items` are those of the conversation, for the pictures of the turn's
    /// steps and the cards that were answered; `me` and `device` say who this is.
    func rows(_ items: [ChatItem], me: String, device: String) -> [Row] {
        var rows = [Row]()
        if ran["line"]?.string == "untested" { rows.append(.untested) }
        let runs = runs
        rows += runs.map(Row.run)
        if let more = count("more"), more > 0 {
            rows.append(.rest(id: "more", words: String(localized: "\(more) more", bundle: bundle), failed: nil))
        }
        if let others = count("others"), others > 0 {
            let words =
                runs.isEmpty
                ? commands(others)
                : others == 1
                    ? String(localized: "1 other command", bundle: bundle)
                    : String(localized: "\(others) other commands", bundle: bundle)
            let failed = count("othersFailed").flatMap { failed -> String? in
                guard failed > 0 else { return nil }
                return String(
                    localized: "ran.others.failed %@", defaultValue: "\(Self.outOf(failed, bundle: bundle)) failed",
                    bundle: bundle)
            }
            rows.append(.rest(id: "others", words: words, failed: failed))
        }
        if let pictures = count("pictures"), pictures > 0 {
            let all = items.filter { $0.kind == "step" && $0.turn == turn.id }.flatMap(ChatPicture.of)
            if !all.isEmpty { rows.append(.pictures(all)) }
        }
        for (at, clip) in (ran["clips"]?.array ?? []).enumerated() {
            guard let path = Self.plain(clip["path"]) else { continue }
            rows.append(
                .clip(
                    id: "clip-\(at)", name: path.split(separator: "/").last.map(String.init) ?? path,
                    size: Self.count(clip["bytes"]).map { Int64($0).formatted(.byteCount(style: .file)) }, path: path))
        }
        for (at, told) in (ran["answers"]?.array ?? []).enumerated() {
            rows.append(answer(told, id: "answer-\(at)", items, me: me, device: device))
        }
        if let access = turn["access"]?.string, ["auto", "full"].contains(access) {
            let name =
                access == "auto"
                ? String(localized: "Auto", bundle: bundle) : String(localized: "Full Access", bundle: bundle)
            rows.append(.note(id: "access", words: String(localized: "Ran with \(name).", bundle: bundle)))
        }
        if ran["unseen"]?.bool == true {
            rows.append(
                .note(
                    id: "unseen", words: String(localized: "What its sub-agents ran is not told here.", bundle: bundle))
            )
        }
        return rows
    }

    var runs: [Run] {
        var same = [String: Int]()
        return (ran["runs"]?.array ?? []).map { told in
            let id = (told["step"]?.string ?? "") + " " + (told["what"]?.string ?? "")
            same[id, default: 0] += 1
            return run(told, id: same[id] == 1 ? id : id + " \(same[id] ?? 0)")
        }
    }

    private func run(_ told: ChatValue, id: String) -> Run {
        let how = told["how"]?.string
        let stale = told["stale"]?.bool == true
        let passed = Self.count(told["passed"])
        var sign = Sign.unknown
        var ended = String(localized: "result not known", bundle: bundle)
        switch how {
        case "passed":
            sign = stale || told["then"]?.string != nil ? .before : .passed
            if let passed, let skipped = Self.count(told["skipped"]), skipped > 0 {
                ended = String(localized: "\(passed) passed, \(skipped) skipped", bundle: bundle)
            } else if let passed {
                ended = String(localized: "\(passed) passed", bundle: bundle)
            } else {
                ended = String(localized: "passed", bundle: bundle)
            }
        case "failed":
            sign = stale ? .before : .failed
            if let failed = Self.count(told["failed"]), failed > 0 {
                ended =
                    passed.map { String(localized: "\(failed) failed, \($0) passed", bundle: bundle) }
                    ?? String(localized: "\(failed) failed", bundle: bundle)
            } else if let exit = told["exit"]?.int, exit != 0 {
                ended = String(localized: "exit \(String(exit))", bundle: bundle)
            } else {
                ended = String(localized: "failed", bundle: bundle)
            }
        case "none": (sign, ended) = (.before, String(localized: "0 tests ran", bundle: bundle))
        case "running": (sign, ended) = (.running, String(localized: "running", bundle: bundle))
        case "unfinished": (sign, ended) = (.unfinished, String(localized: "did not finish", bundle: bundle))
        case "refused": (sign, ended) = (.unfinished, String(localized: "not allowed", bundle: bundle))
        default: break
        }
        if ["passed", "failed", "none"].contains(how ?? ""),
            let time = Self.count(told["ms"]).flatMap({ ChatTime.duration($0, bundle: bundle) })
        {
            ended += " · " + time
        }
        let typed = Self.plain(told["what"]) ?? ""
        let at = place(told["at"])
        return Run(
            id: id, step: told["step"]?.string ?? "", what: at?.what ?? typed, typed: typed, place: at?.place,
            sign: sign, ended: ended, began: sign == .running ? told["began"]?.number : nil, more: more(told))
    }

    /// Which of several repositories a run was in, and its command without
    /// the way there. Of one in none of them nothing is told but how it was
    /// typed; and that stands where one is not told whole.
    private func place(_ at: ChatValue?) -> (place: Run.Place, what: String)? {
        guard let name = Self.plain(at?["name"]).map(turn.short), let what = Self.plain(at?["what"])
        else { return nil }
        let place = Run.Place(
            words: String(localized: "ran.in %@", defaultValue: "in \(name)", bundle: bundle),
            after: String(localized: "ran.in.after %@", defaultValue: "in \(name)", bundle: bundle))
        return (place, what)
    }

    /// What hides how a run ended, what came after it, which of several it
    /// was and whose.
    private func more(_ told: ChatValue) -> String {
        var said = [String]()
        switch told["why"]?.string {
        case "piped":
            if let hid = Self.plain(told["hid"]) {
                let hid = Self.through(hid, bundle: bundle)
                said.append(
                    String(localized: "Its output went through \(hid), which hides how it ended.", bundle: bundle))
            } else {
                said.append(
                    String(
                        localized: "Its output went through another command, which hides how it ended.", bundle: bundle)
                )
            }
        case "joined":
            said.append(
                String(localized: "It ran in one line with other commands, which hides how it ended.", bundle: bundle))
        case "untold": said.append(String(localized: "The agent tells no exit status.", bundle: bundle))
        default: break
        }
        if told["stale"]?.bool == true { said.append(String(localized: "Files changed after this.", bundle: bundle)) }
        if let then = Self.plain(told["then"]) {
            said.append(
                String(
                    localized: "\(then) ran after this. Whether it changed files is not known here.", bundle: bundle))
        }
        if told["how"]?.string == "passed", let times = Self.count(told["times"]), times >= 2 {
            said.append(String(localized: "Passed on the \(Self.nth(times, bundle: bundle)) run.", bundle: bundle))
        }
        if told["in"]?.string != nil { said.append(String(localized: "By a sub-agent.", bundle: bundle)) }
        return said.joined(separator: " ")
    }

    /// What an output went through, in Turkish with the ending that says so,
    /// as its name is read: "tail’den", "cat’ten".
    static func through(_ name: String, bundle: Bundle = .main) -> String {
        let read = ["head": "hed", "cat": "ket"][name] ?? name
        return BranchWords.turkish(bundle) ? name + "’" + BranchWords.ending(read) : name
    }

    /// "3rd", in Turkish "3.".
    static func nth(_ number: Int, bundle: Bundle = .main) -> String {
        if BranchWords.turkish(bundle) { return "\(number)." }
        let ends = ["th", "st", "nd", "rd", "th", "th", "th", "th", "th", "th"]
        return "\(number)" + ((11...13).contains(number % 100) ? "th" : ends[number % 10])
    }

    /// What a person allowed or not, and who it was.
    private func answer(_ told: ChatValue, id: String, _ items: [ChatItem], me: String, device: String) -> Row {
        let what = Self.plain(told["what"]) ?? ""
        let sign: Sign
        let words: String
        switch told["said"]?.string {
        case "yes": (sign, words) = (.allowed, String(localized: "Allowed \(what)", bundle: bundle))
        // The answer's own words say what it stands for.
        case "always": (sign, words) = (.allowed, ChatWords.local(what))
        case "no":
            // One in words of its own, as "Never allow e.com", is said in
            // them, as by its card in the conversation, where that is here.
            let card = items.first { $0.kind == "ask" && $0.id == told["ask"]?.string }
            let no = card?["choices"]?.array?.first { $0["id"]?.string == card?["answer"]?["choice"]?.string }
            sign = .refused
            if let name = no?["name"]?.string, !name.hasPrefix("Don’t Allow") {
                words = ChatWords.local(name) + (no?["standing"]?.bool == true ? "" : ": " + what)
            } else {
                words = String(localized: "Not allowed: \(what)", bundle: bundle)
            }
        default: (sign, words) = (.unknown, String(localized: "Answered", bundle: bundle) + " " + what)
        }
        let card = items.first { $0.kind == "ask" && $0.id == told["ask"]?.string }
        return .answer(
            id: id, sign: sign, words: words,
            who: told["by"]?.string.map { ChatAsk.signed($0, me: me, device: device, bundle: bundle) },
            why: card.flatMap(ChatAsk.stays).map { ChatVisible.text(ChatWords.shared.lines($0)) })
    }
}

// MARK: The button

/// A sign of What Ran, as large as the words beside it.
struct ChatRanSign: View {
    let sign: ChatRan.Sign
    let size: CGFloat

    var body: some View {
        Group {
            if let symbol = sign.symbol {
                Image(systemName: symbol).foregroundStyle(sign.ink)
            } else {
                // On the line of the words, where any other would stand.
                Image(systemName: "circle").hidden().overlay { ProgressView().controlSize(.mini) }
            }
        }
        .chatFont(size: size).accessibilityHidden(true)
    }
}

/// Under an answer, what ran in its turn: a press opens What Ran.
struct ChatRanButton: View {
    let line: ChatRan.Line
    var short = false
    let press: () -> Void

    var body: some View {
        Button(action: press) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                ChatRanSign(sign: line.sign, size: 14)
                Text(verbatim: short ? line.short : line.words).multilineTextAlignment(.leading)
            }
            .chatFont(size: ChatType.line, digits: true)
            .padding(.horizontal, 12).padding(.vertical, 3.5).frame(minHeight: 32)
            .background(Plane.raised, in: .rect(cornerRadius: 10))
            .contentShape(.rect.inset(by: -4))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: line.words))
        .accessibilityHint("Opens What Ran")
        .accessibilityIdentifier("chat-ran")
    }
}
