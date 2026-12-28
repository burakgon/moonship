import MoonshipBridge
import SwiftUI
import Testing
import UIKit

@testable import Moonship

/// Diagrams and formulas in the answers of a chat: when they are drawn, what stands there until then or instead, and
/// that what is read stays where it is.
@MainActor @Suite(.serialized) struct ChatDrawingsTests {
    private static let flow = "flowchart LR\n  App --> Core\n  Core --> Keeper"
    private let dark = ChatDrawing.Colors(.dark, contrast: .standard)

    private func fence(_ text: String, _ lang: String = "mermaid") -> String { "```\(lang)\n\(text)\n```" }
    private func answer(_ id: String, _ text: String, at: Int = 2) -> [String: Any] {
        ["id": id, "kind": "text", "at": at, "turn": "t", "text": text]
    }
    /// The chat's agent wrote this.
    private func write(_ items: [[String: Any]], in chat: ScriptedChat) throws {
        let line = try JSONSerialization.data(withJSONObject: ["n": 0, "set": items] as [String: Any])
        chat.say(String(decoding: line, as: UTF8.self))
    }
    private func until(_ what: () -> Bool, _ place: SourceLocation = #_sourceLocation) async throws {
        for _ in 0..<2500 where !what() { try await Task.sleep(for: .milliseconds(4)) }
        #expect(what(), sourceLocation: place)
    }
    /// What comes of a text.
    private func drawn(_ what: ChatDrawing.What, _ text: String) async throws -> ChatDrawing {
        let one = ChatDrawings.shared.one(what, text, in: dark)
        try await until { one.drawn != nil || one.why != nil }
        return one
    }

    @Test func aDiagramStandsForItsTextOnceItsFenceIsClosed() async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        try await chat.appear()
        let text = Self.flow + "\n  Keeper --> A\(Int.random(in: 0..<1 << 30))"
        try write([answer("a", "Look:\n\n```mermaid\n" + text).merging(["open": true]) { $1 }], in: chat)
        try await chat.until { chat.feed.items.contains { $0.id == "a" } }
        try await Task.sleep(for: .milliseconds(300))
        #expect(!chat.shows("chat-diagram"))
        try write([answer("a", "Look:\n\n" + fence(text) + "\n\nAnd so on.")], in: chat)
        try await chat.until { chat.shows("chat-diagram") }
        // Its text comes back, and its picture.
        try await chat.press("chat-diagram-text")
        try await chat.until { !chat.shows("chat-diagram") }
        try await chat.press(label: String(localized: "Show Diagram"))
        try await chat.until { chat.shows("chat-diagram") }
        // Large, in place of the whole chat, and back.
        try await chat.press("chat-diagram-large")
        try await chat.until { chat.shows("look-diagram") }
        #expect(chat.feed.drawings.at?.text == text)
        try await chat.press("look-close")
        try await chat.until { chat.feed.drawings.at == nil && !chat.shows("look-diagram") }
        #expect(chat.shows("chat-diagram"))
    }

    @Test func whatIsNotDrawnSaysWhy() async throws {
        let long = "flowchart LR\n" + (0..<9000).map { "  n\($0) --> n\($0 + 1)" }.joined(separator: "\n")
        for (what, text, why) in [
            (ChatDrawing.What.diagram, "flowchart LR\n  App --> Core\n  Core --> --> Keeper", ChatDrawing.Why.line(3)),
            (.diagram, "zenuml\n  title Reach", .kind),
            (.diagram, "%%{init: {}}%%\nvenn-beta\n  set a", .kind),
            (.diagram, long, .large), (.block, "\\frac{a}{", .formula), (.line, "\\nosuchthing{", .formula),
            (.block, String(repeating: "x+", count: 5000), .large),
        ] {
            let one = try await drawn(what, text)
            // What is wrong in a line is told by what draws it.
            let plain = if case .line(let at, let said) = one.why, !said.isEmpty { ChatDrawing.Why.line(at) } else { one.why }
            #expect(one.drawn == nil && plain == why, "\(text.prefix(40)): \(String(describing: one.why))")
        }
        let english = Bundle(for: ChatDrawingsMarker.self)
        #expect(ChatDrawing.Why.line(3).words(bundle: english) == "Not drawn: line 3 could not be read.")
        #expect(
            ChatDrawing.Why.line(3, said: "unexpected edge.").words(bundle: english)
                == "Not drawn: line 3 could not be read: unexpected edge.")
        #expect(ChatDrawing.Why.slow.words(bundle: english) == "Not drawn: it took too long.")
        #expect(ChatDrawing.Why.kind.words(bundle: english) == "Not drawn: Moonship cannot draw this kind yet.")
        #expect(ChatDrawing.Why.large.words(bundle: english) == "Not drawn: it is too large.")
        #expect(ChatDrawing.Why.formula.words(bundle: english) == "Not drawn: this formula could not be read.")
        #expect(ChatDrawing.Why.failed.words(bundle: english) == "Not drawn.")
        // The sentence stands under the text, and only what failed for no fault of its own can be tried again.
        let chat = try await ScriptedChat()
        defer { chat.end() }
        try await chat.appear()
        try write([answer("a", fence("flowchart LR\n  App --> --> Core"))], in: chat)
        try await chat.until { chat.shows("chat-not-drawn") }
        #expect(!chat.shows("chat-draw-again") && !chat.shows("chat-diagram"))
    }

    @Test func thePictureStaysUntilItIsDrawnInOtherColours() async throws {
        let one = try await drawn(.diagram, Self.flow)
        let before = try #require(one.drawn)
        let light = ChatDrawing.Colors(.light, contrast: .standard)
        #expect(light != dark)
        ChatDrawings.shared.ask(for: one, in: light)
        #expect(one.drawn?.weight == before.weight && one.colors == dark)
        try await until { one.colors == light }
        #expect(one.drawn?.size == before.size)
        // Turned back and forth at once: the colours asked for last are those it has.
        ChatDrawings.shared.ask(for: one, in: dark)
        ChatDrawings.shared.ask(for: one, in: light)
        ChatDrawings.shared.ask(for: one, in: dark)
        try await until { one.colors == dark }
        try await Task.sleep(for: .milliseconds(200))
        #expect(one.colors == dark && one.drawn != nil)
    }

    @Test func aTextMadeToBreakItStopsNothing() async throws {
        let deep = String(repeating: "{", count: 4000)
        let square = String(repeating: "[", count: 3000)
        for text in [
            "flowchart TD\n" + String(repeating: "subgraph a\n", count: 3000),
            "mindmap\n" + (0..<900).map { String(repeating: " ", count: $0) + "n" }.joined(separator: "\n"),
            "sequenceDiagram\n" + String(repeating: "loop x\n", count: 2000), "flowchart LR\n  a" + square,
            "stateDiagram-v2\n" + String(repeating: "state a {\n", count: 3000), "flowchart LR\n  \u{202e}a --> \u{0}b",
            "erDiagram\n  A ||--o{ B : \"\"",
        ] { _ = try await drawn(.diagram, text) }
        for text in [
            deep, "\\frac" + deep, String(repeating: "\\sqrt{", count: 1000), "\\def\\a{\\a\\a}\\a",
            String(repeating: "x^{", count: 2000), "\u{0}\u{ffff}",
        ] {
            for what in [ChatDrawing.What.block, .line] { _ = try await drawn(what, text) }
        }
        #expect(try await drawn(.diagram, Self.flow).drawn != nil)
    }

    /// The first and the last row of ink in a part of a picture.
    private func ink(_ picture: CGImage, _ columns: Range<Int>) -> ClosedRange<Int>? {
        let (width, height) = (picture.width, picture.height)
        var bytes = [UInt8](repeating: 0, count: width * height)
        let grey = CGColorSpaceCreateDeviceGray()
        CGContext(
            data: &bytes, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width, space: grey,
            bitmapInfo: 0)?
            .draw(picture, in: CGRect(x: 0, y: 0, width: width, height: height))
        let rows = (0..<height).filter { y in columns.contains { bytes[y * width + $0] < 128 } }
        return rows.first.map { $0...rows[rows.count - 1] }
    }

    @Test func aFormulaStandsOnTheLineOfItsWords() async throws {
        for (formula, down) in [("x", 0.0), ("\\frac{x}{x}", 0.4), ("x", 0)] {
            let one = try await drawn(.line, formula)
            let base = try #require(one.drawn)
            #expect((base.size.height - base.base) / Drawing.points > down)
            for size in [17.0, 40] {
                // An x of the words, room, and the formula: its x stands as low as theirs.
                guard case .paragraph(let spans)? = ChatMarkdown.blocks("xx \\(\(formula)\\)").first else { return }
                let line = ChatSpans.words(
                    spans, theme: .light, size: size, formulas: [formula: one], room: 300, scale: 3)
                #expect(line.said == "xx " + formula)
                let renderer = ImageRenderer(
                    content: line.text.font(.system(size: size)).foregroundStyle(.black).padding(20).background(.white))
                renderer.scale = 3
                let picture = try #require(renderer.cgImage)
                let words = try #require(ink(picture, 0..<Int(60 + 3 * size)))
                let drawn = try #require(ink(picture, Int(60 + 3.8 * size)..<picture.width))
                if formula == "x" {
                    #expect(abs(words.upperBound - drawn.upperBound) <= 3, "\(size): \(words) \(drawn)")
                } else {
                    #expect(
                        drawn.upperBound > words.upperBound && drawn.lowerBound < words.lowerBound,
                        "\(size): \(words) \(drawn)")
                }
            }
        }
    }

    /// However large a formula says it is, its picture is one that memory bears.
    @Test func aFormulasPictureIsNoLargerThanMemoryBears() async throws {
        for rule in ["\\rule{100em}{100em}", "\\rule{1em}{500em}", "\\rule{500em}{1em}"] {
            let one = try await drawn(.block, rule)
            let picture = try #require(one.picture(by: 17 / Drawing.points, scale: 3)?.cgImage)
            #expect(max(picture.width, picture.height) <= 8001, "\(rule): \(picture.width) × \(picture.height)")
            #expect(picture.width * picture.height <= 10_010_000, "\(rule): \(picture.width) × \(picture.height)")
        }
        // Nor is it higher than any is among words.
        let tall = try await drawn(.line, "\\rule{1em}{500em}")
        guard case .paragraph(let spans)? = ChatMarkdown.blocks("x \\(\(tall.text)\\)").first else { return }
        let line = ChatSpans.words(
            spans, theme: .light, size: 17, formulas: [tall.text: tall], room: 300, scale: 3)
        let picture = try #require(ImageRenderer(content: line.text).cgImage)
        #expect(picture.height <= 2440, "\(picture.height)")
    }

    /// Nor do those of an answer take more room together, however many it has: they are smaller then. A usual one's are
    /// as large as its words.
    @Test func theDrawingsOfAnAnswerShareTheRoomThatMemoryBears() {
        #expect(Drawing.share(of: 300 * 330 * 50) == 1)
        for count in [2, 60, 2600] {
            let room = CGFloat(count) * 1700 * 1700
            let share = Drawing.share(of: room)
            #expect(room * share * share <= 5_300_000 && room * share * share > 2_500_000, "\(count): \(share)")
        }
        // One more seldom has them all painted anew.
        #expect(Set((1...2600).map { Drawing.share(of: CGFloat($0) * 1700 * 1700) }).count < 16)
    }

    /// The pixels that the system holds of what is painted under a layer: a diagram's are not its layer's contents.
    private func held(_ layer: CALayer) -> CGFloat {
        let painted = layer.contents != nil || "\(type(of: layer))".hasSuffix("DrawingLayer")
        let own = painted ? layer.bounds.width * layer.bounds.height * pow(layer.contentsScale, 2) : 0
        return (layer.sublayers ?? []).reduce(own) { $0 + held($1) }
    }

    /// An answer full of very large ones: each of them is smaller, wherever it stands, and its row as high as it was
    /// measured.
    @Test(arguments: ["alone", "among words", "diagrams"])
    func whatIsHeldOfAnAnswerFullOfLargeDrawingsHasItsBounds(_ kind: String) async throws {
        let salt = Int.random(in: 100_000..<1_000_000)
        let texts = (0..<(kind == "diagrams" ? 24 : 8)).map { n in
            switch kind {
            case "alone": "\\rule{100em}{\(n + 50).\(salt)em}"
            case "among words": "\\rule{20em}{\(n + 141).\(salt)em}"
            default:
                """
                %%{init: {"flowchart": {"rankSpacing": 3000}}}%%
                flowchart TD
                  a\(n)\(salt) --> b & c & d & e & f & g
                """
            }
        }
        let (what, words): (ChatDrawing.What, String) =
            switch kind {
            case "alone": (.block, texts.map { "$$\($0)$$" }.joined(separator: "\n\n"))
            case "among words": (.line, texts.map { "Word \\(\($0)\\)" }.joined(separator: " "))
            default: (.diagram, texts.map { fence($0) }.joined(separator: "\n\n"))
            }
        let chat = try await ScriptedChat()
        defer { chat.end() }
        try await chat.appear()
        try write([answer("a", "So:\n\n" + words)], in: chat)
        try await chat.until { chat.feed.items.contains { $0.id == "a" } }
        let ones = texts.map { ChatDrawings.shared.one(what, $0, in: dark) }
        try await until { ones.allSatisfy { $0.drawn != nil } }
        let list = try #require(self.list(chat.field?.window))
        try await until { list.collection.contentSize.height > 1000 }
        try await Task.sleep(for: .milliseconds(600))
        let pixels = held(list.collection.layer)
        #expect(pixels > 5_000_000 && pixels < 50_000_000, "\(pixels)")
        #expect(ChatDrawings.shared.painted <= ChatDrawings.pixels, "\(ChatDrawings.shared.painted)")
        for case let cell as ChatListCell in list.collection.visibleCells {
            #expect(abs(cell.frame.height - cell.height(width: cell.bounds.width)) < 1)
        }
    }

    /// A paragraph of very many formulas shows all of itself.
    @Test func aParagraphIsAsLongAsItsWordsHoweverManyFormulasItHas() async throws {
        let one = try await drawn(.line, "x")
        func height(_ count: Int) throws -> CGFloat {
            let text = (0..<count).map { "word\($0) \\(x\\)" }.joined(separator: " ")
            guard case .paragraph(let spans)? = ChatMarkdown.blocks(text).first else { return 0 }
            let line = ChatSpans.words(spans, theme: .light, size: 17, formulas: ["x": one], room: 300, scale: 3)
            #expect(line.said == text.replacing("\\(", with: "").replacing("\\)", with: ""))
            return UIHostingController(rootView: line.text.font(.system(size: 17)).frame(width: 300))
                .sizeThatFits(in: CGSize(width: 300, height: CGFloat.greatestFiniteMagnitude)).height
        }
        let few = try height(12)
        for count in [120, 1200] {
            let many = try height(count)
            #expect(many > few * CGFloat(count) / 12 * 0.8, "\(count): \(many), and 12: \(few)")
        }
    }

    /// The last pixels of a picture on its ground, whose size is no whole number of them.
    @Test func aPictureHasItsGroundToItsEdges() async throws {
        let list = try #require(try await drawn(.diagram, Self.flow).drawn)
        let by = 300.4 / (list.size.width + 32)
        let picture = try #require(list.picture(by: by, scale: 1, ground: 0xff_ff_ff, around: 16).cgImage)
        #expect(picture.width == 301 && ink(picture, 300..<301) == nil)
    }

    @Test func aPageWithoutDrawingsShowsTheText() async throws {
        let blocks = ChatMarkdown.blocks("A \\(x\\) here\n\n" + fence(Self.flow) + "\n\n$$x$$")
        _ = try await drawn(.diagram, Self.flow)
        func names(_ page: some View) async throws -> [String] {
            let scene = try #require(
                UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
            let window = UIWindow(windowScene: scene)
            window.rootViewController = UIHostingController(rootView: page)
            window.isHidden = false
            defer {
                window.isHidden = true
                window.rootViewController = nil
            }
            ScriptedChat.heard
            try await Task.sleep(for: .milliseconds(500))
            var names = [String]()
            _ = ScriptedChat.element(in: window) {
                if let name = ScriptedChat.name(of: $0), name.hasPrefix("chat-") { names.append(name) }
                return false
            }
            return names
        }
        #expect(try await !names(ChatMarkdownView(blocks: blocks)).contains("chat-diagram"))
        let chat = try await names(ChatMarkdownView(blocks: blocks).environment(ChatDrawingLook()))
        #expect(chat.contains("chat-diagram") && chat.contains("chat-formula"))
    }

    /// A chat's list, once it is on the screen.
    private func list(_ view: UIView?) -> ChatListView? {
        view as? ChatListView ?? view?.subviews.lazy.compactMap { self.list($0) }.first
    }

    /// Keeps what draws busy for a second or so: what is asked for meanwhile waits.
    private func busy() -> ChatDrawing {
        let star = (0..<2900).map { "r-->n\(Int.random(in: 0..<9))\($0)" }.joined(separator: "\n")
        return ChatDrawings.shared.one(.diagram, "flowchart TD\n" + star, in: dark)
    }

    /// `within`: the diagram stands in the very answer that is read, over its last words.
    @Test(arguments: [false, true]) func whatIsReadStaysWhereItIsAsDrawingsComeOverIt(within: Bool) async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        try await chat.appear()
        func words(_ count: Int) -> String {
            (0..<count).map { "Line \($0) of what is read." }.joined(separator: "\n\n")
        }
        let mark = Int.random(in: 0..<1 << 30)
        func tall(_ n: Int) -> String {
            "flowchart TD\n  a\(mark) --> b\(n)\n  b\(n) --> c\n  c --> d\n  d --> e\n  e --> f"
        }
        let slow = busy()
        try write(
            (0..<6).map { answer("a\($0)", ($0 < 2 ? fence(tall($0)) + "\n\n" : "") + words(14), at: $0 + 2) }, in: chat
        )
        try await chat.until { chat.feed.items.count == 6 }
        let list = try #require(self.list(chat.field?.window))
        try await chat.until { list.shown.count >= 6 }
        // Scrolled up, to the last words of the second answer, or to those of the third.
        list.release()
        let whole = list.collection.contentSize.height
        let foot = try #require(
            list.collection.layoutAttributesForItem(
                at: IndexPath(item: list.shown.firstIndex { $0.hasSuffix("a2") } ?? 2, section: 0))
        ).frame
        let top = list.collection.adjustedContentInset.top
        list.collection.contentOffset.y = (within ? foot.minY - 120 : foot.maxY - 120) - top
        list.collection.layoutIfNeeded()
        try await Task.sleep(for: .milliseconds(100))
        let read = try #require(list.places().max { $0.value < $1.value })
        // The answers over it took their heights as text, and take those of their pictures now.
        #expect(slow.why == nil, "What draws was not busy long enough.")
        let last = ChatDrawings.shared.one(.diagram, tall(1), in: dark)
        #expect(last.drawn == nil)
        try await until { last.drawn != nil }
        try await Task.sleep(for: .milliseconds(500))
        #expect(list.collection.contentSize.height - whole > 200)
        let after = try #require(list.places()[read.key])
        #expect(abs(after - read.value) < 1, "\(read) \(after)")
    }

    /// Each row on the screen is as high as what stands in it.
    @Test func aRowIsAsHighAsWhatItShows() async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        try await chat.appear()
        let text = Self.flow + "\n  Keeper --> B\(Int.random(in: 0..<1 << 30))"
        try write([answer("a", "Look:\n\n" + fence(text) + "\n\nAnd so on.")], in: chat)
        try await chat.until { chat.shows("chat-diagram") }
        let list = try #require(self.list(chat.field?.window))
        func fits(_ place: SourceLocation = #_sourceLocation) async throws {
            try await Task.sleep(for: .milliseconds(400))
            for case let cell as ChatListCell in list.collection.visibleCells {
                #expect(abs(cell.frame.height - cell.height(width: cell.bounds.width)) < 1, sourceLocation: place)
            }
        }
        try await fits()
        try await chat.press("chat-diagram-text")
        try await chat.until { !chat.shows("chat-diagram") }
        try await fits()
        try await chat.press(label: String(localized: "Show Diagram"))
        try await chat.until { chat.shows("chat-diagram") }
        try await fits()
    }
}

private final class ChatDrawingsMarker {}
