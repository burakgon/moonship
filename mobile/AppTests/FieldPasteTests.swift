import Foundation
import Testing
import UIKit
import UniformTypeIdentifiers

@testable import Moonship
@testable import MoonshipBridge

/// What is pasted where words go to an agent: words as words, a picture and a file with them.
@Suite struct FieldPasteTests {
    @Test func aPictureAndAFileGoWithTheWordsAndWordsStayWords() {
        func pasted(_ kinds: String..., named: String? = nil) -> FieldPasted { FieldPasted(kinds, named: named) }
        #expect(pasted("public.png") == .file(.png) && pasted("public.heic", "public.jpeg") == .file(.heic))
        #expect(pasted("com.adobe.pdf") == .file(.pdf) && pasted("public.mpeg-4") == .file(.mpeg4Movie))
        // A picture that a page has its address with, and the cells of a table, which come as one, too.
        #expect(pasted("public.png", "public.url") == .file(.png))
        #expect(pasted("public.utf8-plain-text", "public.png") == .words && pasted("public.rtf", "public.tiff") == .words)
        #expect(pasted("com.apple.flat-rtfd", "public.utf8-plain-text") == .mixed)
        #expect(pasted("public.utf8-plain-text") == .words && pasted("public.url") == .words && pasted() == .words)
        // A file of words is that file, where it is copied as one.
        #expect(pasted("net.daringfireball.markdown", "public.utf8-plain-text", named: "notes.md") != .words)
        #expect(pasted("public.utf8-plain-text", named: "See you.") == .words)
    }

    @Test func wordsWithPicturesComeApart() throws {
        let words = NSMutableAttributedString(string: "Look at this: ")
        let picture = UIGraphicsImageRenderer(size: CGSize(width: 4, height: 4)).pngData { $0.fill(CGRect(x: 0, y: 0, width: 4, height: 4)) }
        let wrapper = FileWrapper(regularFileWithContents: picture)
        wrapper.preferredFilename = "sketch.png"
        let one = NSTextAttachment()
        one.fileWrapper = wrapper
        words.append(NSAttributedString(attachment: one))
        words.append(NSAttributedString(string: " and mend it.\n"))
        let data = try words.data(
            from: NSRange(location: 0, length: words.length), documentAttributes: [.documentType: NSAttributedString.DocumentType.rtfd])
        let parts = try #require(FieldPasted.parts(data))
        #expect(parts.words == "Look at this:  and mend it." && parts.pictures.map(\.name) == ["sketch"] && parts.pictures[0].bytes == picture)
        #expect(FieldPasted.parts(Data("none".utf8))?.pictures.isEmpty != false)
    }

    @Test @MainActor func filesOfAnotherComputerSayThatTheyStay() {
        let one = ChatValue(["path": "/orbit/src/a.rs", "name": "a.rs"]), other = ChatValue(["path": "/orbit/b.rs"])
        #expect(FieldOver.stays([], on: "workbench") == nil)
        let there = "workbench"
        #expect(
            FieldOver.stays([one], on: there)
                == String(localized: "\("a.rs") does not come along: it lies on \(there), with the other chat."))
        #expect(
            FieldOver.stays([other, one], on: there)
                == String(localized: "\("b.rs") and \(1) more do not come along: they lie on \(there), with the other chat."))
    }
}
