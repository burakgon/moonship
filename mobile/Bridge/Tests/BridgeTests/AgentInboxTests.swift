import Foundation
import Testing

@testable import MoonshipBridge

@Test func desktopQuestionAndInboxExtensionsAreOptionalAndMustBeComplete() throws {
    var w = Writer()
    w.tag(14, 7)
    w.string("Review changes")
    w.string("pi")
    w.flag(false)
    w.u32(0)
    for s in ["working", "", "pi", ""] { w.string(s) }
    w.u64(42)
    w.flag(false)
    w.string("/project")
    w.string("Review")
    guard case .facts(let old) = try Reply.decode(w.data) else { throw BridgeFailure.malformed }
    #expect(old.questions == 0 && old.questionRevision == 0 && !old.needsAttention)
    w.flag(false)
    let base = w
    w.u32(3)
    w.u64(UInt64.max - 3)
    guard case .facts(let new) = try Reply.decode(w.data) else { throw BridgeFailure.malformed }
    #expect(new.questions == 3 && new.questionRevision == UInt64.max - 3)
    #expect(new.status == "working" && new.attentionStatus == "blocked")
    #expect(new.attentionKind == "question" && new.needsAttention)
    var other = new
    other.status = "blocked"
    other.kind = "auth"
    #expect(other.attentionKind == "auth")
    other.kind = "permission"
    #expect(other.attentionKind == "permission")
    other.exitStatus = 0
    #expect(!other.needsAttention)
    var more = w
    more.u32(1)
    more.string("Sign in at App Store Connect")
    guard case .facts(let waits) = try Reply.decode(more.data) else { throw BridgeFailure.malformed }
    #expect(waits.elsewhere && waits.asksFor == "Sign in at App Store Connect" && new.asksFor.isEmpty)
    for n in 1...11 {
        #expect(throws: BridgeFailure.self) { try Reply.decode(w.data.dropLast(n)) }
    }
    for (count, revision) in [(0, 1), (129, 3), (1, 0)] {
        var invalid = base
        invalid.u32(UInt32(count))
        invalid.u64(UInt64(revision))
        #expect(throws: BridgeFailure.self) { try Reply.decode(invalid.data) }
    }
    var side = Writer()
    side.tag(13, 1, 0, 7, 0, 0, 0, 8)
    guard case .sidebar(let before) = try Reply.decode(side.data) else { throw BridgeFailure.malformed }
    #expect(before.focus == 7 && before.inboxRevision == 0)
    side.u64(0xffff_aaaa_ffff_ffff)
    guard case .sidebar(let after) = try Reply.decode(side.data) else { throw BridgeFailure.malformed }
    #expect(after.focus == 7 && after.inboxRevision == 0xffff_aaaa_ffff_ffff)
    for n in 1...7 {
        #expect(throws: BridgeFailure.self) { try Reply.decode(side.data.dropLast(n)) }
    }
}

@Test func inboxRequestEncodingsMatchTheRustCore() throws {
    let overview = try Request.agentOverview.encode()
    #expect(overview == Data([5, 0, 0, 0, 40, 14, 0, 0, 0]))
    let tab = try Request.askTab(parent: 4, agent: "pi", model: "", task: true, text: "Audit", key: "k").encode()
    var ask = try Request.ask(parent: 4, agent: "pi", model: "", task: true, text: "Audit", key: "k").encode()
    ask[5] = 15
    #expect(tab == ask)
    let human = try Request.humanReply(3, "turn", "Yes", "new").encode()
    var legacy = try Request.reply(3, "turn", "Yes", "new").encode()
    legacy[5] = 18
    #expect(legacy == human)
    let single = try Request.agentTurn("q").encode()
    var history = try Request.history("q").encode()
    history[history.count - 4] = 0
    #expect(single == history)
    #expect(
        try Request.dismissQuestions(7, 0x0807_0605_0403_0201).encode()
            == Data([13, 0, 0, 0, 49, 7, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]))
    #expect(throws: BridgeFailure.self) { try Request.dismissQuestions(7, 0).encode() }
}
