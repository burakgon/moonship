import Foundation
#if !ALERTS_EXTENSION
    import MoonshipBridge
#endif

/// What an alert says, in the phone's language. Its words have a table of
/// their own, all that the extension takes of the app's beside the engine's.
struct AlertWords: Sendable {
    var bundle = Bundle.main
    var engine = ChatWords.shared

    // MARK: Where nothing of it may be read

    /// No key opens it, or it came before.
    var news: String { String(localized: "News from an agent", table: "Alerts", bundle: bundle) }
    /// "Lock Moonship" is on.
    var locked: String { String(localized: "Open Moonship to read it.", table: "Alerts", bundle: bundle) }

    /// What the phone shows in the place of its words where it hides them.
    func kind(_ kind: AlertKind?) -> String {
        switch kind {
        case .asks: String(localized: "An agent asks you", table: "Alerts", bundle: bundle)
        case .done: String(localized: "An agent finished", table: "Alerts", bundle: bundle)
        case .failed: String(localized: "An agent stopped with an error", table: "Alerts", bundle: bundle)
        case .limit: String(localized: "A limit ran out", table: "Alerts", bundle: bundle)
        case .checks: String(localized: "Checks of a pull request", table: "Alerts", bundle: bundle)
        case .tasks: String(localized: "A scheduled task ran", table: "Alerts", bundle: bundle)
        case .renewed: String(localized: "A limit renewed", table: "Alerts", bundle: bundle)
        case .resets: String(localized: "A banked reset is about to end", table: "Alerts", bundle: bundle)
        case nil: news
        }
    }

    // MARK: What it says

    /// Who has news, and what: "Claude Code needs your approval".
    func title(_ news: AlertNews, from computer: String) -> String {
        switch news.what {
        case .test, .renew: return "Moonship"
        case .answered: return String(localized: "Answered on \(computer)", table: "Alerts", bundle: bundle)
        case .notice, nil: break
        }
        // The engine's own sentences: its table has them.
        let does: String? =
            switch news.kind {
            case .asks: news.approval ? "needs your approval" : "asks you"
            case .done: "finished"
            case .failed: "stopped with an error"
            default: nil
            }
        guard news.what != nil, let does, !news.agent.isEmpty else { return engine.local(news.title) }
        return engine.local("\(news.agent) \(does)")
    }

    /// Whose it is. `computer`: said only where the phone has several.
    func under(_ news: AlertNews, on computer: String?) -> String {
        // Without a project the row is what a program is called by: the engine's words.
        let row = news.project.isEmpty ? engine.local(news.row) : news.row
        return [computer ?? "", news.project, row].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    func words(_ news: AlertNews, from computer: String) -> String {
        switch news.what {
        case .test: return String(localized: "Alerts from \(computer) arrive here.", table: "Alerts", bundle: bundle)
        case .renew: return String(localized: "Open Moonship once to keep its alerts.", table: "Alerts", bundle: bundle)
        default: break
        }
        var lines = [engine.sentences(news.words)]
        if news.more == 1 {
            lines.append(String(localized: "And 1 more waits", table: "Alerts", bundle: bundle))
        } else if news.more > 1 {
            lines.append(String(localized: "And \(news.more) more wait", table: "Alerts", bundle: bundle))
        }
        return lines.filter { !$0.isEmpty }.joined(separator: "\n")
    }
}
