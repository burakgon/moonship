import Testing

@testable import MoonshipBridge

/// What becomes of what was said before it stands in a field: the cases of a window's
/// (`app/voice/words.rs`), and a phone's own.
@Suite struct SpokenWordsTests {
    @Test func soundsMadeWhileThinkingAreLeftOut() {
        let cases = [
            ("Um, so we ship it.", "en-US", "So we ship it."),
            ("we, uh, ship it", "en-US", "we, ship it"),
            ("Hmm? Really", "en-US", "Hmm? Really"),
            ("UM is a word here", "en-US", "UM is a word here"),
            ("Bunu ııı yarın yapalım", "tr-TR", "Bunu yarın yapalım"),
            ("Eee, tamam.", "tr-TR", "Tamam."),
            ("Eee, iyi.", "tr-TR", "İyi."),
            // An English one is a word in Turkish.
            ("um", "tr-TR", "um"),
            ("hum along hmmm", "en-US", "hum along"),
            ("", "en-US", ""),
            ("uh.", "en-US", ""),
            ("two lines\nare one", "en", "two lines are one"),
        ]
        for (said, language, words) in cases {
            #expect(SpokenWords.withoutFillers(said, language: language) == words, "\(said)")
        }
    }

    @Test func wordsLandWithASpaceOnlyWhereTheyWouldTouchAWord() {
        let cases = [
            ("", "Hello", "", "", ""), ("fix the", "build", "", " ", ""), ("fix the ", "build", " now", "", ""),
            ("fix the", "build", "now", " ", " "), ("(", "see", ")", "", ""), ("word", ", then", "", "", ""),
            ("日本", "語", "です", "", ""), ("x", "", "y", "", ""), ("He said “hi”", ".", "", "", ""),
            // The scripts of other people are written with spaces, but for some.
            ("Привет", "мир", "", " ", ""), ("שלום", "עולם", "", " ", ""), ("मैं ठीक हूँ।", "आप कैसे हैं", "", " ", ""),
            ("كيف حالك؟", "أنا بخير", "", " ", ""), ("He said “hi”", "then", "", " ", ""),
            ("Wait…", "then", "", " ", ""),
        ]
        for (before, said, after, lead, trail) in cases {
            let made = SpokenWords.spacing(before.last, said, after.first)
            #expect(made.lead == lead && made.trail == trail, "\(before)|\(said)|\(after)")
        }
    }

    @Test func aSentenceBeginsWithACapitalOfItsLanguage() {
        #expect(SpokenWords.capitalized("iyi olur", language: "tr-TR") == "İyi olur")
        #expect(SpokenWords.capitalized("it works", language: "en-US") == "It works")
        for before in ["", "Done. ", "Really?", "one line\n", "Wait…"] {
            #expect(SpokenWords.beginsSentence(before), "\(before)")
        }
        for before in ["fix the", "first, ", "("] { #expect(!SpokenWords.beginsSentence(before), "\(before)") }
    }
}

/// Where what is heard lands, beside what its person writes there meanwhile.
@Suite struct SpokenLandingTests {
    /// A field that is talked into: `|` is its caret, `[` and `]` around what is marked.
    private struct Field {
        var now: SpokenField
        var landing: SpokenLanding

        init(_ shown: String) {
            var (text, marks) = ("", [Int]())
            for letter in shown {
                if "|[]".contains(letter) { marks.append(text.count) } else { text.append(letter) }
            }
            now = SpokenField(text, marks.isEmpty ? nil : marks[0]..<marks[marks.count - 1])
            landing = SpokenLanding(now)
        }

        var shown: String {
            var letters = Array(now.text)
            letters.insert(contentsOf: now.selection.isEmpty ? "|" : "]", at: now.selection.upperBound)
            if !now.selection.isEmpty { letters.insert("[", at: now.selection.lowerBound) }
            return String(letters)
        }

        mutating func hear(_ words: String, _ language: String = "en-US") -> String {
            now = landing.put(words, language: language, in: now) ?? now
            return shown
        }

        /// The person writes `words`, in place of what is at `range`; at the caret without one.
        mutating func write(_ words: String, over range: Range<Int>? = nil) {
            var letters = Array(now.text)
            let range = range ?? now.selection
            letters.replaceSubrange(range, with: words)
            let caret = range.lowerBound + words.count
            now = SpokenField(String(letters), caret..<caret)
        }
    }

    @Test func wordsComeWhileOneSpeaksAndMayChange() {
        var field = Field("|")
        #expect(field.hear("fix") == "Fix|")
        #expect(field.hear("fix this build") == "Fix this build|")
        #expect(field.hear("fix the build. Then ship it") == "Fix the build. Then ship it|")
        #expect(field.landing.any)
        // The same words once more change nothing: the field is not written to.
        let same = field.landing.put("fix the build. Then ship it", language: "en-US", in: field.now)
        #expect(same == nil)
        #expect(field.hear("") == "|")
    }

    @Test func wordsLandWhereTheCaretStands() {
        var field = Field("Look at the| parser first.")
        #expect(field.hear("whole new") == "Look at the whole new| parser first.")
        #expect(field.hear("old") == "Look at the old| parser first.")
        // Where the caret touches the next word, a space is kept between them.
        field = Field("Look at |parser")
        #expect(field.hear("the") == "Look at the| parser")
        #expect(field.hear("the old") == "Look at the old| parser")
    }

    /// One who had marked words did not ask for them to be gone.
    @Test func whatIsMarkedStays() {
        var field = Field("[first words. second words.]")
        #expect(field.hear("third words") == "first words. second words. Third words|")
    }

    @Test func oneMayWriteMeanwhile() {
        var field = Field("Hello |")
        #expect(field.hear("new text") == "Hello new text|")
        field.write("Please. ", over: 0..<0)
        #expect(field.shown == "Please. |Hello new text")
        // The caret stays where its person has it.
        #expect(field.hear("new text here") == "Please. |Hello new text here")
        field.write(", thanks", over: field.now.text.count..<field.now.text.count)
        #expect(field.hear("new text here too") == "Please. Hello new text here too, thanks|")
        // What of it the person changed is theirs: only what is said after that comes there.
        field.write("words", over: 18..<22)
        #expect(field.now.text == "Please. Hello new words here too, thanks")
        #expect(field.hear("new text here too and more") == "Please. Hello new words| here too and more, thanks")
        #expect(field.hear("new text here too and nothing") == "Please. Hello new words| here too and nothing, thanks")
    }

    @Test func whatIsTakenBackLeavesTheRest() throws {
        var field = Field("One. | Four.")
        #expect(field.hear("two three") == "One. Two three| Four.")
        let taken = field.landing.back(from: field.now)
        let back = try #require(taken)
        #expect(back.field == SpokenField("One.  Four.", 5..<5) && back.words == "Two three")
        #expect(field.landing.back(from: back.field) == nil)
        // What was written into it is the person's, and stays.
        field = Field("|")
        #expect(field.hear("two three") == "Two three|")
        field.write("x", over: 1..<1)
        #expect(field.landing.back(from: field.now) == nil)
    }

    @Test func anotherLanguageGoesOnBehindWhatWasSaid() {
        var field = Field("|")
        #expect(field.hear("iyi günler", "tr-TR") == "İyi günler|")
        field.landing.settle(field.now)
        #expect(field.hear("open the parser") == "İyi günler open the parser|")
        #expect(field.hear("open") == "İyi günler open|")
    }

    /// A letter of several signs is one: a caret never lands inside it.
    @Test func lettersOfSeveralSignsStayWhole() {
        var field = Field("👩‍👩‍👧 é|")
        #expect(field.hear("ok") == "👩‍👩‍👧 é ok|")
        field.write("👨‍👩‍👧", over: 0..<1)
        #expect(field.hear("okay then").hasPrefix("👨‍👩‍👧|") && field.now.text == "👨‍👩‍👧 é okay then")
    }
}
