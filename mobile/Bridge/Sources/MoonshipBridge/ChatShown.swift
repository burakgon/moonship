import Foundation

/// A picture that an answer shows where it is written, `![words](target)`, alone in its paragraph: it is itself
/// there, and no more among those under the answer. The program of the chat says which of the answer's pictures it
/// is (0.52), and so how large it is before a byte of it is here. In a line of words, or in a table, it stays a link.
public struct ShownPicture: Hashable, Sendable {
    public enum Is: Hashable, Sendable {
        /// This one of its answer's pictures, by its number.
        case there(Int)
        case not(Why)
        /// One of the web. Nothing fetches it before its reader asks for it: its server would be told that somebody
        /// reads the answer.
        case web(URL)
        /// It is a film or a sound (0.54), this one of its answer's.
        case plays(Int)
    }

    /// Why there is none: no file is there, it is none that is shown, it is larger than those are, or it was not
    /// read in the time a chat has for it.
    public enum Why: String, Sendable { case gone, kind, large, late }

    /// What it is called there: "" where it has no words.
    public let words: String
    /// How its file is written there.
    public let target: String
    public let `is`: Is

    public init(words: String, target: String, is what: Is) { (self.words, self.target, self.is) = (words, target, what) }

    /// `blocks`, the words of `item`, with its pictures in the place of each paragraph that has nothing else, all of
    /// them known or of the web.
    public static func placed(_ blocks: [MarkdownBlock], of item: ChatItem) -> [MarkdownBlock] {
        item.isAnswer && blocks.contains(where: shows) ? placed(blocks, Told(pictures: item["pictures"]?.array ?? [], media: item.media)) : blocks
    }

    /// What the program says of those an answer names.
    private struct Told {
        let pictures: [ChatValue]
        let media: [ChatMedia]
    }

    /// Whether a paragraph in it begins with a picture: of most answers there is none, and they are read at every
    /// word that comes.
    private static func shows(_ block: MarkdownBlock) -> Bool {
        switch block {
        case .paragraph(let spans): spans.first { !$0.text.allSatisfy(\.isWhitespace) }?.picture == true
        default: block.inside.contains { shows($0.block) }
        }
    }

    private static func placed(_ blocks: [MarkdownBlock], _ told: Told) -> [MarkdownBlock] {
        blocks.map { block in
            switch block {
            case .paragraph(let spans): return alone(spans, told).map(MarkdownBlock.pictures) ?? block
            case .quote(let blocks): return .quote(placed(blocks, told))
            case .callout(let of, let blocks): return .callout(of, placed(blocks, told))
            case .folded(let title, let open, let blocks): return .folded(title: title, open: open, blocks: placed(blocks, told))
            case .notes(let notes): return .notes(notes.map { MarkdownNote(name: $0.name, blocks: placed($0.blocks, told)) })
            case .list(let ordered, let start, var items):
                for at in items.indices { items[at].blocks = placed(items[at].blocks, told) }
                return .list(ordered: ordered, start: start, items: items)
            default: return block
            }
        }
    }

    private static func alone(_ spans: [MarkdownSpan], _ told: Told) -> [ShownPicture]? {
        var all = [ShownPicture]()
        for span in spans {
            guard span.picture, let target = span.link else {
                if span.text.allSatisfy(\.isWhitespace) { continue }
                return nil
            }
            guard let known = known(target, told) else { return nil }
            all.append(ShownPicture(words: span.text == target ? "" : span.text, target: target, is: known))
        }
        return all.isEmpty ? nil : all
    }

    /// What the picture is that an answer shows by `target`. None where nothing is known of it.
    private static func known(_ target: String, _ told: Told) -> Is? {
        if let plays = told.media.first(where: { $0.written.map { $0 == target } ?? leads(target, to: $0.file) }) { return .plays(plays.n) }
        let told = told.pictures
        let at = told.firstIndex { $0["as"]?.string == target }
            ?? told.firstIndex { $0["as"] == nil && $0["file"]?.string.map { leads(target, to: $0) } == true }
        guard let at else { return web(target).map(Is.web) }
        if let width = told[at]["w"]?.number, let height = told[at]["h"]?.number, width >= 1, height >= 1 { return .there(at) }
        return told[at]["why"]?.string.map { .not(Why(rawValue: $0) ?? .kind) }
    }

    /// The address of one of the web that may be fetched from here: over a line nobody else reads, and with no name
    /// or word of a person in it.
    public static func web(_ target: String) -> URL? {
        let whole = target.hasPrefix("//") ? "https:" + target : target
        guard whole.count < 4096, whole.lowercased().hasPrefix("https://"), let url = URL(string: whole), host(of: url) != nil,
            url.user() == nil, url.password() == nil
        else { return nil }
        return url
    }

    /// The name of its server as the net has it: one of other letters that looks like a known one reads otherwise.
    public static func host(of url: URL) -> String? {
        let host = URLComponents(url: url, resolvingAgainstBaseURL: false)?.encodedHost?.lowercased()
        return host?.isEmpty == false ? host : nil
    }

    /// Whether the file at `path` is the one that `target` names, for a program that does not say so (before 0.52).
    static func leads(_ target: String, to path: String) -> Bool {
        let target = target.hasPrefix("file://") ? String(target.dropFirst(7)) : target
        if target.hasPrefix("/") { return target == path }
        var within = target.hasPrefix("~/") ? target.dropFirst(2) : target[...]
        while within.hasPrefix("./") { within = within.dropFirst(2) }
        return !within.isEmpty && path.hasSuffix("/" + within)
    }

    /// The numbers of the answer's pictures that stand in these blocks.
    public static func numbers(in blocks: [MarkdownBlock]) -> Set<Int> {
        numbers(in: blocks) { if case .there(let n) = $0 { n } else { nil } }
    }

    /// The same of its films and sounds.
    public static func playing(in blocks: [MarkdownBlock]) -> Set<Int> {
        numbers(in: blocks) { if case .plays(let n) = $0 { n } else { nil } }
    }

    private static func numbers(in blocks: [MarkdownBlock], _ number: (Is) -> Int?) -> Set<Int> {
        var all = Set<Int>()
        for block in blocks {
            switch block {
            case .pictures(let shown): all.formUnion(shown.compactMap { number($0.is) })
            default: all.formUnion(numbers(in: block.inside.map(\.block), number))
            }
        }
        return all
    }
}
