import MoonshipBridge
import SwiftUI

/// A file that an answer names in plain words, as the program of the chat
/// found it there (0.48): the words as they stand in it, the whole path, and
/// where a press on them leads.
struct LinkedFile: Equatable {
    let words: String
    let path: String
    let target: String

    init?(_ told: ChatValue) {
        guard let words = told["words"]?.string, !words.isEmpty, let path = told["path"]?.string, path.hasPrefix("/")
        else { return nil }
        (self.words, self.path) = (words, path)
        target = "\(path)#L\(told["line"]?.int ?? 1)"
    }

    /// Whether the words may begin or end at this place of a text, and are no
    /// part of a longer one. The rule is the program's, `begins_at` and
    /// `ends_at` in chat/paths.rs.
    static func begins(_ text: String, at place: String.Index) -> Bool {
        text.unicodeScalars[..<place].last.map { $0.properties.isWhitespace || before.contains($0) } ?? true
    }

    /// Before a full stop only where the sentence ends with that.
    static func ends(_ text: String, at place: String.Index) -> Bool {
        let closes = { (one: Unicode.Scalar) in one.properties.isWhitespace || after.contains(one) }
        var rest = text.unicodeScalars[place...].makeIterator()
        guard let next = rest.next() else { return true }
        guard next == "." else { return closes(next) }
        return rest.next().map { $0 == "." || closes($0) } ?? true
    }

    private static let before = Set("([{<>'\"“‘«„,;=*|—–".unicodeScalars)
    private static let after = Set("()[]{}<>'\"’”»“,;:!?…*|—–。，、；：！？".unicodeScalars)
}

extension MarkdownBlock {
    /// The same with a link at each place where plain words name one of `files`.
    func linking(_ files: [LinkedFile]) -> Self {
        func all(_ spans: [MarkdownSpan]) -> [MarkdownSpan] { spans.flatMap { $0.linking(files) } }
        switch self {
        case .paragraph(let spans): return .paragraph(all(spans))
        case .heading(let level, let spans): return .heading(level: level, spans: all(spans))
        case .quote(let blocks): return .quote(blocks.map { $0.linking(files) })
        case .list(let ordered, let start, var items):
            for at in items.indices { items[at].blocks = items[at].blocks.map { $0.linking(files) } }
            return .list(ordered: ordered, start: start, items: items)
        case .table(let align, let head, let rows):
            return .table(align: align, head: head.map(all), rows: rows.map { $0.map(all) })
        case .code, .formula, .rule, .page, .pictures: return self
        }
    }
}

extension MarkdownSpan {
    /// Its parts: the words of a file each as one of its own, a link to that.
    /// Of two that fit at one place the longer. Code and a link stay whole.
    fileprivate func linking(_ files: [LinkedFile]) -> [Self] {
        guard !code, link == nil, formula == nil, text.contains("/") else { return [self] }
        var found = [(at: Range<String.Index>, target: String)]()
        for file in files {
            var from = text.startIndex
            while let at = text.range(of: file.words, options: .literal, range: from..<text.endIndex) {
                let whole = LinkedFile.begins(text, at: at.lowerBound) && LinkedFile.ends(text, at: at.upperBound)
                if whole { found.append((at, file.target)) }
                from = whole ? at.upperBound : text.unicodeScalars.index(after: at.lowerBound)
            }
        }
        guard !found.isEmpty else { return [self] }
        found.sort { ($0.at.lowerBound, $1.at.upperBound) < ($1.at.lowerBound, $0.at.upperBound) }
        func part(_ range: Range<String.Index>, _ target: String? = nil) -> Self {
            var one = self
            (one.text, one.link) = (String(text[range]), target)
            return one
        }
        var parts = [Self]()
        var from = text.startIndex
        for (at, target) in found where at.lowerBound >= from {
            if from < at.lowerBound { parts.append(part(from..<at.lowerBound)) }
            parts.append(part(at, target))
            from = at.upperBound
        }
        if from < text.endIndex { parts.append(part(from..<text.endIndex)) }
        return parts
    }
}

/// The files that a conversation's answers name in plain words, which are links
/// there as those that they name as code are. Its program is asked for them as
/// an answer comes near to what is in sight: once, again where it is told anew,
/// and once more when its turn is over, as a file may have been made meanwhile.
@MainActor @Observable final class ChatLinked {
    /// How many answers one question may be for.
    static let most = 40
    /// What an answer was as it was asked for.
    private struct Asked: Equatable { let text: String, over: Bool }

    private var files = [String: [LinkedFile]]()
    @ObservationIgnored private var asked = [String: Asked]()
    @ObservationIgnored private var near = [(id: String, now: Asked)]()
    /// One question at a time.
    @ObservationIgnored private var asking: Task<Void, Never>?
    @ObservationIgnored private let session: ChatSession
    /// Nothing is asked while the chat is not in front.
    @ObservationIgnored var inFront = false {
        didSet { if inFront, !oldValue { ask() } }
    }

    init(_ session: ChatSession) { self.session = session }

    /// These answers are near to what is in sight; `running`: the turn at work.
    func near(_ answers: [ChatItem], running: String?) {
        near = answers.filter { !$0.open }
            .map { ($0.id, Asked(text: $0.text, over: $0.turn == nil || $0.turn != running)) }
        ask()
    }

    private func ask() {
        guard inFront, asking == nil, session.ready, session.hello?.paths == true else { return }
        var of = [String]()
        for (id, now) in near where of.count < Self.most && asked[id] != now {
            asked[id] = now
            if now.text.contains("/") {
                of.append(id)
            } else if files[id] != nil {
                files[id] = nil
            }
        }
        guard !of.isEmpty else { return }
        asking = Task {
            do {
                let answer = try await session.request(["do": "paths", "of": of], again: false)
                guard !Task.isCancelled else { return }
                for id in of { files[id] = answer["paths"]?[id]?.array?.compactMap(LinkedFile.init) }
                asking = nil
                ask()
            } catch {
                guard !Task.isCancelled else { return }
                asking = nil
                // The connection was lost: they are asked for again once the chat is told anew.
                if case ChatFailure.refused = error { return }
                for id in of { asked[id] = nil }
            }
        }
    }

    /// Another numbering of its items began: the ids may be those of others.
    func forget() {
        asking?.cancel()
        (asking, asked, near) = (nil, [:], [])
        if !files.isEmpty { files = [:] }
    }

    /// The blocks of an answer with its files as links: those that a press opens
    /// from here.
    func linked(_ blocks: [MarkdownBlock], of id: String, in place: CodeFiles?) -> [MarkdownBlock] {
        guard let place, let files = files[id]?.filter({ place.holds(ChatLink(path: $0.path)) }), !files.isEmpty
        else { return blocks }
        return blocks.map { $0.linking(files) }
    }
}
