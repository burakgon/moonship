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
}

extension UITextView {
    /// Presses a key of a keyboard, with another one held.
    fileprivate func press(_ key: UIKeyboardHIDUsage, with held: UIKeyboardHIDUsage? = nil) async throws {
        if let held { hand(held, down: true) }
        hand(key, down: true)
        try await Task.sleep(for: .milliseconds(50))
        hand(key, down: false)
        if let held { hand(held, down: false) }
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
