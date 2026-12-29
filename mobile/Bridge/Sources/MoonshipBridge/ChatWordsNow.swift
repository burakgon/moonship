import Foundation

/// Apart from `ChatWords.swift`, which the alerts' extension has too: that one knows no chat.
extension ChatWords {
    /// What the agent does now, as its chat tells it in one line (0.48). Of a `step` the
    /// agent's own words for that stay as they are; else it is the step's title and what
    /// that is done to, as its row has them. How many more go on beside it comes last.
    public func now(_ english: String, step: ChatItem?) -> String {
        guard !whole.isEmpty else { return english }
        let own = (step?["about"]?.string ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        if own.hasPrefix(english) { return english }
        let others = patterns.first { $0.key == "%1$@ and %2$@ more" }
        let beside = others?.places(in: english)
        let words = beside?.first.map(String.init) ?? english
        let told: String
        if !own.isEmpty {
            told = words
        } else if let step, step.kind == "step" {
            let what = (step["short"]?.string ?? step["what"]?.string ?? "").prefix { !$0.isNewline }
            told = [local(step["title"]?.string ?? ""), String(what)].filter { !$0.isEmpty }.joined(separator: ": ")
        } else {
            // One that is not heard says what another press on Stop does, too.
            told = sentences(words)
        }
        guard let others, let beside else { return told }
        return others.said([Substring(told), beside[1]])
    }
}
