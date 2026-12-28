import MoonshipBridge
import SwiftUI

/// A line that begins with a typed "!", alone in the field: it is run in the chat's folder, as the
/// agent's own program runs one, and its output comes into the conversation. A run is only ever
/// what a person typed as that line: words that were pasted, kept, quoted or brought back stay
/// words, whatever they begin with.
extension ChatFeed {
    /// The chat's program runs lines.
    var runsLines: Bool { state?.can.contains("shell") == true }

    /// Whether what the field holds is run, and not said.
    var isLine: Bool {
        writing.isLine && Self.line(draft) != nil && attached.isEmpty && reading == 0 && extras.empty
            && editing == nil && runsLines
    }

    /// The command of a line to run; nil for words. Of one that has only its "!" it is empty.
    static func line(_ words: String) -> String? {
        guard words.hasPrefix("!"), !words.contains(where: \.isNewline) else { return nil }
        // What the keyboard makes of two hyphens and of a quote, for a text, is another thing to a shell.
        let typed = ["—": "--", "–": "--", "“": "\"", "”": "\"", "‘": "'", "’": "'", "…": "..."]
        return typed.reduce(String(words.dropFirst())) { $0.replacing($1.key, with: $1.value) }
            .trimmingCharacters(in: .whitespaces)
    }

    /// Whether the field holds a line once it changes to `words`: a "!" typed into an empty one
    /// begins it, and without that, or with a second line, it holds words again.
    func staysLine(_ words: String) -> Bool {
        if words == "!", draft.isEmpty {
            return runsLines && !isForCard && attached.isEmpty && extras.empty && editing == nil
        }
        return writing.isLine && Self.line(words) != nil
    }

    /// Runs it. What did not run stands in the field again, as a line still, with why; where
    /// something else is written there by then, why names it.
    func runLine() {
        guard let line = Self.line(draft) else { return }
        guard !line.isEmpty else { return problemWithSend = String(localized: "Write the command after the !.") }
        guard ready else { return problemWithSend = String(localized: "The computer is not reachable. Nothing was run.") }
        Tick.light()
        let typed = draft
        (problemWithSend, draft) = (nil, "")
        sayDraft()
        stand.goesToEnd()
        hasRead()
        Task {
            do {
                // Over this connection alone: hours later nobody expects it to run.
                try await session.request(["do": "shell", "command": line], again: false)
                tookIt()
            } catch ChatFailure.refused(let why) {
                sentOff = nil
                comeBack(typed, why: ChatWords.sentences(why))
            } catch {
                sentOff = nil
                comeBack(typed, why: String(localized: "The connection was lost: look whether it ran before you run it again."))
            }
        }
    }

    private func comeBack(_ line: String, why: String) {
        Tick.failed()
        if draft.isEmpty, attached.isEmpty, extras.empty, editing == nil {
            draft = line
            writing.isLine = true
            typed()
            problemWithSend = why
        } else {
            problemWithSend = String(localized: "“\(line)” did not run: \(why)")
        }
    }
}
