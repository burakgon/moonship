import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// What the keys of a keyboard do in a chat's field. They come as the system hands them to the app,
/// so that the field itself and the buttons' shortcuts have their say, too.
@MainActor @Suite(.serialized) struct ChatKeysTests {
    private static let said: [[String: Any]] = [
        ["id": "u1", "kind": "user", "text": "Mend the row", "state": "sent"],
        ["id": "t1", "kind": "turn", "began": 5, "ms": 9_000, "end": "done"],
        ["id": "x1", "kind": "text", "turn": "t1", "text": "Done."],
    ]

    /// The empty field, as it is written in with no keyboard on the screen.
    private func field(of talk: ScriptedChat) async throws -> UITextView {
        try await talk.appear()
        let field = try #require(talk.field)
        field.inputView = UIView()
        #expect(field.becomeFirstResponder())
        try await Task.sleep(for: .milliseconds(300))
        return field
    }

    @Test func returnSendsAndBeginsALineWithShiftOrOption() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: Self.said)
        let field = try await field(of: talk)
        // In the empty field the arrow up has what was said last, to be written on at its end.
        try await field.press(.keyboardUpArrow)
        try await field.press(.keyboard1)
        for held in [UIKeyboardHIDUsage.keyboardLeftShift, .keyboardLeftAlt] {
            try await field.press(.keyboardReturnOrEnter, with: held)
            try await field.press(.keyboard1)
        }
        let words = "Mend the row1\n1\n1"
        #expect(talk.feed.draft == words && talk.asked("send").isEmpty)
        try await field.press(.keyboardReturnOrEnter)
        try await talk.until { talk.asked("send").count == 1 }
        #expect(talk.asked("send").first?["text"] as? String == words)
        // What is written next goes there, too, and beside words the arrow is the caret's.
        try await field.press(.keyboard1)
        try await field.press(.keyboardUpArrow)
        #expect(talk.feed.draft == "1" && field.isFirstResponder)
        try await field.press(.keyboardReturnOrEnter, with: .keyboardLeftGUI)
        try await talk.until { talk.asked("send").count == 2 }
    }

    @Test func returnEndsAWordHalfMadeByAnInputMethodBeforeItSends() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: Self.said)
        let field = try await field(of: talk)
        field.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0))
        try await field.press(.keyboardReturnOrEnter)
        #expect(talk.feed.draft == "に" && talk.asked("send").isEmpty && field.isFirstResponder)
        try await field.press(.keyboardReturnOrEnter)
        try await talk.until { talk.asked("send").first?["text"] as? String == "に" }
    }

    @Test func escapeStopsTheTurnWhereNothingIsWritten() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.working = true
        talk.begin(
            with: Self.said + [
                ["id": "u2", "kind": "user", "text": "And the tests", "state": "sent"],
                ["id": "t2", "kind": "turn", "began": 5],
            ])
        let field = try await field(of: talk)
        try await field.press(.keyboard1)
        try await field.press(.keyboardEscape)
        #expect(talk.feed.draft == "1" && talk.asked("stop").isEmpty)
        // Return goes into the turn, not after it.
        try await field.press(.keyboardReturnOrEnter)
        try await talk.until { talk.asked("send").first?["when"] as? String == "now" }
        try await field.press(.keyboardEscape)
        try await talk.until { talk.asked("stop").count == 1 }
    }

    // MARK: With a card over the field

    private static let running: [String: Any] = [
        "id": "a1", "of": "allow", "title": "Run this command?", "code": "rm -r build",
        "choices": [["id": "yes", "name": "Allow"], ["id": "no", "name": "Don’t Allow", "no": true]],
    ]

    /// A chat whose agent asks whether to run a command, and a field beside it that has the caret, as that of
    /// another chat has.
    private func asking(
        _ words: String = "", selected: TerminalID? = nil
    ) async throws -> (talk: ScriptedChat, other: UITextView) {
        let talk = try await ScriptedChat()
        talk.begin(with: Self.said)
        try await talk.appear()
        if let selected { talk.host.selected = selected }
        talk.feed.write(words)
        let card = try await talk.ask(Self.running)
        try await talk.until { talk.feed.stood == talk.feed.stand(card) }
        let other = UITextView(frame: CGRect(x: 0, y: 60, width: 80, height: 40))
        other.inputView = UIView()
        try #require(talk.window?.rootViewController?.view).addSubview(other)
        #expect(other.becomeFirstResponder())
        try await Task.sleep(for: .milliseconds(300))
        return (talk, other)
    }

    /// Said against a command it is sent, also before a word of it is there and while the last are on their way:
    /// the same keys allow nothing meanwhile.
    @Test func whatOneSaysIsSentAndAllowsNothing() async throws {
        let (talk, other) = try await asking()
        defer { talk.end() }
        let ear = MadeUpEar()
        talk.feed.talk.start(ear, "en-US")
        // In the very moment it begins, before the view knows of it, and right after.
        try await other.press(.keyboardReturnOrEnter, with: .keyboardLeftGUI)
        #expect(talk.asked("answer").isEmpty)
        if ear.finished == 0 { try await other.press(.keyboardReturnOrEnter, with: .keyboardLeftGUI) }
        #expect(ear.finished == 1 && talk.asked("answer").isEmpty)
        try await other.press(.keyboardReturnOrEnter, with: .keyboardLeftGUI)
        #expect(talk.asked("answer").isEmpty)
        ear.hears("no, move it to the trash")
        ear.tell(.ended)
        try await talk.until { !talk.asked("answer").isEmpty }
        let told = talk.asked("answer")
        #expect(told.count == 1 && told.first?["choice"] as? String == "no")
        #expect(told.first?["words"] as? String == "No, move it to the trash")
    }

    /// The second of two presses as a message goes was meant for that one, too. The card waits for its own Allow.
    @Test func aSecondPressAsAMessageGoesAllowsNothing() async throws {
        let (talk, other) = try await asking("Also the tests")
        defer { talk.end() }
        try await other.press(.keyboardReturnOrEnter, with: .keyboardLeftGUI)
        try await talk.until { talk.asked("send").count == 1 && talk.feed.draft.isEmpty }
        try await other.press(.keyboardReturnOrEnter, with: .keyboardLeftGUI)
        #expect(talk.asked("answer").isEmpty && talk.asks == ["a1"])
        try await talk.press("ask-allow")
        try await talk.until { talk.asked("answer").first?["choice"] as? String == "yes" }
    }

    /// Of two chats beside each other the one that is written in has the keys, else the one in front.
    @Test func theKeysAreForTheChatThatIsWrittenIn() async throws {
        let (talk, other) = try await asking(selected: 6)
        defer { talk.end() }
        let ear = MadeUpEar()
        Ears.scripted = ear
        defer { Ears.scripted = nil }
        for (written, selected) in [(6, 5), (nil, 6)] as [(TerminalID?, TerminalID)] {
            if let written { talk.host.writes(in: written, true) }
            talk.host.selected = selected
            try await Task.sleep(for: .milliseconds(100))
            try await other.press(.keyboardReturnOrEnter, with: .keyboardLeftGUI)
            try await other.press(.keyboardSpacebar, with: .keyboardLeftGUI, .keyboardLeftShift)
            #expect(talk.asked("answer").isEmpty && ear.asked.isEmpty && !talk.feed.talk.isBusy)
            if let written { talk.host.writes(in: written, false) }
        }
        talk.host.selected = 5
        try await Task.sleep(for: .milliseconds(100))
        // The key that begins to listen ends it.
        try await other.press(.keyboardSpacebar, with: .keyboardLeftGUI, .keyboardLeftShift)
        try await talk.until { ear.asked.count == 1 }
        ear.tell(.began)
        try await other.press(.keyboardSpacebar, with: .keyboardLeftGUI, .keyboardLeftShift)
        #expect(ear.finished == 1)
        ear.tell(.ended)
        try await Task.sleep(for: .milliseconds(1_100))
        try await other.press(.keyboardReturnOrEnter, with: .keyboardLeftGUI)
        try await talk.until { talk.asked("answer").first?["choice"] as? String == "yes" }
        // Its own field takes the caret, and lets it go.
        #expect(talk.field?.becomeFirstResponder() == true)
        try await talk.until { talk.host.writtenIn == 5 }
        #expect(other.becomeFirstResponder())
        try await talk.until { talk.host.writtenIn == nil }
    }

    /// Return in the field, pressed while one talks, is the answer with all that is being said for it.
    @Test func returnWaitsForTheLastWords() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: Self.said)
        let field = try await field(of: talk)
        let card = try await talk.ask([
            "id": "a1", "of": "choose", "title": "Which store?", "notes": true,
            "questions": [
                ["id": "q1", "title": "Which store?", "own": true, "choices": [["id": "1", "name": "Files"]]]
            ],
        ])
        try await talk.until { talk.feed.stood == talk.feed.stand(card) }
        talk.feed.choose("1", of: card)
        let ear = MadeUpEar()
        talk.feed.talk.start(ear, "en-US")
        #expect(field.becomeFirstResponder())
        try await talk.until { talk.host.writtenIn == 5 && talk.feed.stood == talk.feed.stand(card) }
        try await field.press(.keyboardReturnOrEnter)
        #expect(ear.finished == 1 && talk.asked("answer").isEmpty)
        ear.hears("only for the cache")
        ear.tell(.ended)
        try await talk.until { !talk.asked("answer").isEmpty }
        let told = try #require(talk.asked("answer").first)
        #expect((told["answers"] as? [String: [String]]) == ["q1": ["1"]])
        #expect((told["notes"] as? [String: String]) == ["q1": "Only for the cache"])
    }
}

extension UITextView {
    /// Presses a key of a keyboard, with others held.
    fileprivate func press(_ key: UIKeyboardHIDUsage, with held: UIKeyboardHIDUsage...) async throws {
        for one in held { hand(one, down: true) }
        hand(key, down: true)
        try await Task.sleep(for: .milliseconds(50))
        hand(key, down: false)
        for one in held { hand(one, down: false) }
        try await Task.sleep(for: .milliseconds(250))
    }

    private func hand(_ key: UIKeyboardHIDUsage, down: Bool) {
        typealias Make = @convention(c) (CFAllocator?, UInt64, UInt32, UInt32, UInt8, UInt32) -> Unmanaged<AnyObject>?
        typealias Aim = @convention(c) (AnyObject, UInt32, UInt8, UInt8, CFString?, Double, Float) -> Void
        let io = dlopen("/System/Library/Frameworks/IOKit.framework/IOKit", RTLD_NOW)
        let board = dlopen(
            "/System/Library/PrivateFrameworks/BackBoardServices.framework/BackBoardServices", RTLD_NOW)
        let way = NSSelectorFromString("_enqueueHIDEvent:")
        // 7 is the page of keyboards.
        guard let make = dlsym(io, "IOHIDEventCreateKeyboardEvent"),
            let aim = dlsym(board, "BKSHIDEventSetDigitizerInfo"),
            let event = unsafeBitCast(make, to: Make.self)(
                nil, mach_absolute_time(), 7, UInt32(key.rawValue), down ? 1 : 0, 0)?.takeRetainedValue(),
            let context = window?.value(forKey: "_contextId") as? UInt32, UIApplication.shared.responds(to: way)
        else {
            Issue.record("No key can be handed to the app here.")
            return
        }
        unsafeBitCast(aim, to: Aim.self)(event, context, 0, 0, nil, 0, 0)
        UIApplication.shared.perform(way, with: event)
    }
}
