import Foundation
import Testing

@testable import MoonshipBridge

/// The cases of reading aloud that every client has.
@Suite struct AloudSpeechTests {
    private static var cases: [String: Any] {
        let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appending(path: "crates/moonship/tests/aloud/cases.json")
        let read = (try? Data(contentsOf: file)).flatMap { try? JSONSerialization.jsonObject(with: $0) }
        return read as? [String: Any] ?? [:]
    }

    private func answers() -> [(name: String, md: String, said: String)] {
        (Self.cases["cases"] as? [[String: Any]] ?? []).compactMap {
            guard let name = $0["name"] as? String, let md = $0["md"] as? String, let said = $0["said"] as? String
            else { return nil }
            return (name, md, said)
        }
    }
    private func list(_ name: String) -> [[Any]] { Self.cases[name] as? [[Any]] ?? [] }
    private func speech(_ answer: String) -> AloudSpeech { AloudSpeech(ChatVisual.blocks(answer)) }

    /// The ways to the parts that fold, in the order they are written.
    private func folds(_ blocks: [MarkdownBlock], _ outer: [Int] = []) -> [[Int]] {
        blocks.enumerated().flatMap { at, block -> [[Int]] in
            let own: [[Int]] = if case .folded = block { [outer + [at]] } else { [] }
            return own + block.inside.flatMap { way, inside in
                // The way to a block ends with its number among those beside it.
                folds([inside], outer + [at] + way.dropLast()).map { path in
                    var path = path
                    path[outer.count + way.count] = way.last ?? 0
                    return path
                }
            }
        }
    }

    @Test func anAnswerIsSaidAsItIsShown() {
        let all = Self.cases["cases"] as? [[String: Any]] ?? []
        #expect(all.count > 40)
        for one in all {
            guard let md = one["md"] as? String, let said = one["said"] as? String else { continue }
            let blocks = ChatVisual.blocks(md)
            let ways = folds(blocks)
            var shut = [[Int]: Bool]()
            for case let fold as [Any] in one["folds"] as? [Any] ?? [] {
                guard let nth = fold.first as? Int, ways.indices.contains(nth) else { continue }
                shut[ways[nth]] = fold.last as? Bool
            }
            #expect(AloudSpeech(blocks) { shut[$0] }.text == said, "\(one["name"] ?? "")")
        }
    }

    /// Whatever is said, each word that was written is found again from its place, and stands in a text of
    /// its block.
    @Test func eachWordIsLitWhereItStandsAndGoneOnWithFromThere() throws {
        for (name, md, _) in answers() {
            let speech = speech(md)
            let units = Units.of(speech.text)
            for word in units.split(whereSeparator: \.isGap) {
                let at = word.startIndex
                let block = try #require(speech.block(at: at), "\(name)")
                guard let place = speech.written(at, word.endIndex).first else { continue }
                #expect(block.paths.contains(place.path) && place.from < place.to, "\(name): \(Units(word).spelt)")
                let from = try #require(speech.said(of: place.path, at: place.from))
                #expect(from <= at && from >= block.from, "\(name): \(Units(word).spelt)")
            }
        }
    }

    @Test func aPressOnAWordGoesOnFromThere() {
        let speech = speech(
            "Einstein wrote $E = mc^2 + \\pi$ in `src/a.rs:7`.\n\n- First item\n- Second item\n\n```ts\ncode();\nmore();\n```\n\nYes."
        )
        func from(_ path: [Int], _ offset: Int) -> String? {
            speech.said(of: path, at: offset).map { from in
                let left = speech.words(from, speech.text.utf16.count)
                return String(left.prefix { $0 != "\n" })
            }
        }
        #expect(from([0], 10) == "wrote formula in a.rs line 7.")
        #expect(from([0], 20) == "formula in a.rs line 7.")
        #expect(from([1, 1, 0], 0) == "Second item.")
        #expect(from([2], 9) == "Code, 2 lines.")
        #expect(from([3], 2) == "Yes.")
        #expect(from([7], 0) == nil)
        #expect(speech.written(0, 8) == [AloudPlace(path: [0], from: 0, to: 8)])
    }

    @Test func eachSentenceIsForAVoiceOfItsLanguage() {
        for case let one as [String: Any] in Self.cases["parts"] as? [Any] ?? [] {
            let speech = speech(one["md"] as? String ?? "")
            let told = (one["parts"] as? [[Any]] ?? []).map { [$0[0] as? String, $0[1] as? String] }
            #expect(speech.parts().map { [speech.words($0.from, $0.to), $0.language] } == told)
        }
        for one in list("languages") {
            #expect(AloudLanguages.of(one[0] as? String ?? "") == one[1] as? String, "\(one[0])")
        }
        let long = speech(String(repeating: "the word is said again and ", count: 400)).parts()
        #expect(long.count == 4 && long.allSatisfy { $0.to - $0.from <= 3500 })
        #expect(zip(long, long.dropFirst()).allSatisfy { $0.to < $1.from })
    }

    @Test func sentencesAndWordsEndInEveryScript() {
        #expect(!list("ends").isEmpty && !list("sentences").isEmpty && !list("split").isEmpty && !list("word").isEmpty)
        for one in list("ends") {
            #expect(AloudSentences.ended(.of(one[0] as? String ?? "")) == one[1] as? Bool, "\(one[0])")
        }
        for one in list("sentences") {
            let whole = Units.of(one[0] as? String ?? "")
            let ends = AloudSentences.ends(whole)
            #expect(zip([0] + ends, ends).map { whole.spelt($0..<$1) } == one[1] as? [String])
        }
        for one in list("split") {
            let whole = Units.of(one[0] as? String ?? "")
            #expect(
                AloudSentences.split(whole, most: one[1] as? Int ?? 1).map { whole.spelt($0) } == one[2] as? [String])
        }
        for one in list("word") {
            guard let words = one[0] as? String, let on = one[1] as? String, let place = words.range(of: on) else {
                Issue.record("no place in \(one)")
                continue
            }
            let whole = Units.of(words)
            #expect(
                whole.spelt(AloudSentences.word(whole, at: place.lowerBound.utf16Offset(in: words))) == one[2]
                    as? String)
        }
    }
}
