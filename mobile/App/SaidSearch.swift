import MoonshipBridge
import SwiftUI

/// What was said in a computer's conversations, found by the words typed: the
/// computer looks, a moment after typing rests, and on while it has more of
/// them to read. An answer to words no longer typed is never shown.
@MainActor @Observable
final class SaidSearch {
    /// What is looked for, and over which connection.
    struct Question: Equatable {
        let words: String
        let connection: UUID

        init(_ typed: String, connection: UUID) {
            words = typed.trimmingCharacters(in: .whitespacesAndNewlines)
            self.connection = connection
        }
        /// One letter is in nearly all of them.
        var asks: Bool { words.count > 1 }
    }

    /// Why a computer did not look.
    enum Refusal: Equatable {
        /// Its Moonship cannot yet.
        case older
        /// Its sentence, in the phone's language.
        case said(String)
    }

    private(set) var question: Question?
    private(set) var found = [SaidConversation]()
    /// How many of its conversations it read, of how many.
    private(set) var read = 0
    private(set) var of = 0
    private(set) var agents: SearchedAgents?
    private(set) var refusal: Refusal?
    private(set) var looking = false
    /// It has been looking for long enough to say so.
    private(set) var slow = false

    /// The most conversations found that are shown: it is asked no further.
    private static let most = 200
    /// How often in a row it may answer that it read no further before it is
    /// asked no more: one that had to list them first has the list the next time.
    private static let tries = 2

    /// How many it read of how many, where it ended before the last of them:
    /// not for having found as many as are shown.
    var short: (read: Int, of: Int)? {
        !looking && read < of && found.count < Self.most ? (read, of) : nil
    }

    /// Looks for what is typed, until the task it runs in is cancelled: words
    /// typed anew, or the sheet put away. `ask` has the computer look from a
    /// place in its conversations on.
    func look(
        for question: Question, rest: Duration = .milliseconds(300),
        ask: (String, Int) async throws -> SaidAnswer
    ) async {
        // The sheet is in sight again, with what it found.
        if question == self.question, !looking, refusal == nil { return }
        self.question = question
        (found, agents, refusal, read, of, slow) = ([], nil, nil, 0, 0, false)
        looking = question.asks
        guard looking else { return }
        let patience = Task { [weak self] in
            try await Task.sleep(for: rest + .milliseconds(500))
            self?.slow = true
        }
        defer { patience.cancel() }
        do {
            try await Task.sleep(for: rest)
            var (from, stuck) = (0, 0)
            repeat {
                let answer = try await ask(question.words, from)
                if Task.isCancelled { return }
                stuck = answer.read > from ? 0 : stuck + 1
                take(answer)
                from = answer.read
            } while read < of && found.count < Self.most && stuck < Self.tries
        } catch {
            if Task.isCancelled { return }
            refusal = (error as? BridgeFailure)?.unknownThere == true ? .older : .said(ResumeCopy.message(error))
        }
        looking = false
    }

    /// What it tells of the words typed: where it looked for others, as while
    /// the computer cannot be asked for these, no more than that they are not
    /// looked for yet.
    func about(_ typed: String) -> SaidSearch {
        let typed = Question(typed, connection: question?.connection ?? UUID())
        if typed.words == question?.words { return self }
        let next = SaidSearch()
        (next.question, next.looking) = (typed, typed.asks)
        return next
    }

    /// Further down its list: what came before stays, and one that moved down
    /// as another was used is not told twice.
    private func take(_ answer: SaidAnswer) {
        let had = Set(found.map(\.conversation.key))
        found += answer.found.filter { !had.contains($0.conversation.key) }
        // What could not be read before was not searched.
        let before = read > 0 ? agents?.whole : nil
        agents = answer.agents
        if let before { agents?.whole.removeAll { !before.contains($0) } }
        (read, of) = (answer.read, answer.of)
    }
}

/// What is said of a search in the conversations of the computer called `name`.
enum SaidCopy {
    /// Where nothing was found, a sentence each: whose conversations were
    /// searched, whose only as chats had there, and what was not. One that
    /// ended early (`short`) may not have come to an agent's.
    static func searched(
        _ agents: SearchedAgents?, short: (read: Int, of: Int)? = nil, on name: String, bundle: Bundle = .main
    ) -> [String] {
        var lines = ended(short, on: name, bundle: bundle)
        if short == nil, let whole = agents?.whole, !whole.isEmpty {
            let names = whole.joined(separator: ", ")
            lines.append(
                String(
                    localized: "Searched: \(names), and the chats you had here in the last 30 days.", bundle: bundle))
        }
        if let chats = agents?.chats, !chats.isEmpty {
            let names = chats.formatted(.list(type: .and))
            lines.append(String(localized: "What was said to \(names) in a Terminal is not searched.", bundle: bundle))
        }
        return lines + lacking(agents, on: name, bundle: bundle)
    }

    /// What it did not search: what it did not come to, and what for want of
    /// something there.
    static func leftOut(
        _ agents: SearchedAgents?, short: (read: Int, of: Int)? = nil, on name: String, bundle: Bundle = .main
    ) -> [String] {
        ended(short, on: name, bundle: bundle) + lacking(agents, on: name, bundle: bundle)
    }

    private static func ended(_ short: (read: Int, of: Int)?, on name: String, bundle: Bundle) -> [String] {
        guard let (read, of) = short else { return [] }
        return [String(localized: "Searched \(read) of \(of) conversations on \(name).", bundle: bundle)]
    }

    private static func lacking(_ agents: SearchedAgents?, on name: String, bundle: Bundle) -> [String] {
        guard let agents else {
            return [
                String(localized: "Update Moonship on \(name) to search Pi and OpenCode there too.", bundle: bundle)
            ]
        }
        return agents.needs.map {
            String(localized: "\($0.agent)’s conversations need \($0.program) on \(name).", bundle: bundle)
        }
    }

    static func refused(_ refusal: SaidSearch.Refusal, on name: String, bundle: Bundle = .main) -> String {
        switch refusal {
        case .older:
            String(
                localized: "Update Moonship on \(name) to find what was said in its conversations.", bundle: bundle)
        case .said(let sentence): sentence
        }
    }
}

extension SaidMessage {
    /// The line as a row shows it: the words looked for underlined, and of a
    /// long way to the first of them only its end, so that they are in sight.
    func shown(before: Int = 24) -> AttributedString {
        var at = line.startIndex
        if let first = spots.map(\.lowerBound).min(), line.distance(from: at, to: first) > before {
            at = line.index(first, offsetBy: -before)
            // From a whole word on, where one begins there.
            if let space = line[at..<first].firstIndex(of: " ") { at = line.index(after: space) }
        }
        var shown = AttributedString(at > line.startIndex ? "…" : "")
        for spot in spots.sorted(by: { $0.lowerBound < $1.lowerBound }) where spot.lowerBound >= at {
            shown += AttributedString(line[at..<spot.lowerBound])
            var words = AttributedString(line[spot])
            words.underlineStyle = Text.LineStyle(pattern: .solid, color: Brand.blue)
            shown += words
            at = spot.upperBound
        }
        return shown + AttributedString(line[at...])
    }
}

/// Under what was found: that the computer still looks, or that it did not
/// look through all, and why.
struct SaidFoot: View {
    let said: SaidSearch
    let name: String

    private var unread: [String] {
        if let refusal = said.refusal { return [SaidCopy.refused(refusal, on: name)] }
        return said.looking || said.question?.asks != true
            ? [] : SaidCopy.leftOut(said.agents, short: said.short, on: name)
    }

    var body: some View {
        if said.looking {
            if said.slow { SaidProgress(said: said) }
        } else if !unread.isEmpty {
            VStack(alignment: .leading, spacing: 2) {
                Text("Not all searched").fontWeight(.medium)
                ForEach(unread, id: \.self) { Text(verbatim: $0) }
            }
            .font(.subheadline).foregroundStyle(Ink.secondary)
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("said-unread")
        }
    }
}

/// The computer looks, and how far it is where it has told.
struct SaidProgress: View {
    let said: SaidSearch

    var body: some View {
        HStack(spacing: 8) {
            ProgressView().controlSize(.small)
            Group {
                if said.read > 0 {
                    Text("Read \(said.read) of \(said.of) conversations…").monospacedDigit()
                } else {
                    Text("Looking…")
                }
            }
            .font(.subheadline).foregroundStyle(Ink.secondary)
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("said-looking")
    }
}

/// In place of a list with no rows: nothing was found, and where that was
/// looked for, or how far the computer came.
struct NothingSaid: View {
    let said: SaidSearch
    let name: String

    var body: some View {
        if said.looking {
            if said.slow { SaidProgress(said: said) }
        } else {
            // The largest text needs more than the room over a keyboard.
            ViewThatFits(in: .vertical) {
                nothing
                ScrollView { nothing }.scrollDismissesKeyboard(.interactively)
            }
        }
    }

    private var nothing: some View {
        ContentUnavailableView {
            Label(title, systemImage: "magnifyingglass")
        } description: {
            VStack(spacing: 8) {
                ForEach(lines, id: \.self) { Text(verbatim: $0) }
            }
            .foregroundStyle(Ink.secondary)
        }
        .accessibilityIdentifier("said-nothing")
    }

    /// What was not read may have it.
    private var title: LocalizedStringKey { said.short == nil ? "Nothing found" : "Not all searched" }

    private var lines: [String] {
        said.refusal.map { [SaidCopy.refused($0, on: name)] }
            ?? SaidCopy.searched(said.agents, short: said.short, on: name)
    }
}
