import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// Who this phone is to its computers, and by which way it reaches one of them.
@MainActor struct ThisPhoneTests {
    /// Where a phone is kept here.
    @MainActor private final class Drawer {
        var kept: ThisPhone.Record?
        var saves = 0
        var closed = false

        var store: ThisPhone.Store {
            .init(
                read: { [self] in
                    if closed { throw BridgeFailure.malformed }
                    return kept
                },
                save: { [self] in
                    if closed { throw BridgeFailure.malformed }
                    (kept, saves) = ($0, saves + 1)
                })
        }
    }

    @Test func aPhoneIsMadeOnceAndIsTheSameFromThenOn() throws {
        let drawer = Drawer()
        let phone = ThisPhone(store: drawer.store, identifier: "iPhone18,1")
        #expect(drawer.saves == 0)
        let told = try phone.told()
        #expect(NetworkQuestion.Phone.isID(told.id) && drawer.saves == 1)
        #expect(told.name == "iPhone 17 Pro" && told.model == told.name && told.kind == .phone)
        // Its key is the hardware's where that keeps one: both kinds are taken there.
        #expect(["ssh-ed25519 ", "ecdsa-sha2-nistp256 "].contains { told.key.hasPrefix($0) })
        #expect(Data(base64Encoded: told.direct)?.count == 65)
        let again = try ThisPhone(store: drawer.store, identifier: "iPhone18,1").told()
        #expect(again == told && drawer.saves == 1)
    }

    @Test func aPhoneThatCannotBeReadIsNotMadeAnew() throws {
        let drawer = Drawer()
        drawer.closed = true
        let phone = ThisPhone(store: drawer.store, identifier: "iPhone18,1")
        #expect(throws: BridgeFailure.self) { try phone.told() }
        #expect(phone.id == nil && phone.name == "iPhone 17 Pro" && drawer.kept == nil)
        // Read once more, it is there.
        drawer.closed = false
        #expect(phone.id != nil && drawer.saves == 1)
        // A name that cannot be kept is not taken either.
        drawer.closed = true
        #expect(throws: BridgeFailure.self) { try phone.call("Pocket") }
        #expect(phone.given == nil)
    }

    @Test func aPhoneGoesByItsModelUntilItHasANameOfItsOwn() throws {
        let drawer = Drawer()
        let phone = ThisPhone(store: drawer.store, identifier: "iPhone18,1")
        try phone.call("  Ada’s \n phone ")
        #expect(phone.name == "Ada’s phone" && phone.given == phone.name && drawer.kept?.name == phone.name)
        try phone.call(String(repeating: "ş", count: 90))
        #expect(phone.name.count == 64)
        let saves = drawer.saves
        try phone.call(phone.name)
        #expect(drawer.saves == saves)
        try phone.call("iPhone 17 Pro")
        #expect(phone.given == nil)
        try phone.call("Pocket")
        try phone.call(" ")
        #expect(phone.given == nil && phone.name == "iPhone 17 Pro")
    }

    @Test func aPhoneKnowsWhatItIs() {
        func known(_ identifier: String) -> String? {
            PhoneModel.known(identifier).map { "\($0.name) \($0.kind.rawValue)" }
        }
        #expect(known("iPhone18,1") == "iPhone 17 Pro phone" && known("iPhone19,4") == "iPhone Duo fold")
        #expect(known("iPhone19,3") == "iPhone 18 Pro Max phone" && known("iPhone19,7") == known("iPhone19,3"))
        #expect(known("iPad16,3") == "iPad Pro 11-inch (M4) tablet" && known("iPhone99,1") == nil)
        let new = ThisPhone(store: Drawer().store, identifier: "iPhone99,1")
        #expect(["iPhone", "iPad"].contains(new.name))
        // No device stands in the table with two names.
        let all = PhoneModel.table.flatMap { $0.1.split(separator: " ") }
        #expect(Set(all).count == all.count)
    }

    @Test func aNumberBehindItsNameTellsTwoOfAModelApartAndIsNoName() {
        let name = "iPhone 17 Pro"
        for kept in [name, "iPhone 17 Pro 2", "iPhone 17 Pro 13"] { #expect(ThisPhone.same(kept, as: name), "\(kept)") }
        for kept in ["iPhone 17 Pro Max", "iPhone 17", "iPhone 17 Pro ", "iPhone 17 Pro2", "iPhone 17 Pro 2 b"] {
            #expect(!ThisPhone.same(kept, as: name), "\(kept)")
        }
    }
}

/// Several ways to the same thing, of which the one that answers is taken.
@MainActor struct RaceTests {
    private enum Failure: Error { case first, second }
    @MainActor private final class Log {
        var begun = [String]()
        var away = [String]()
    }

    private func way(_ name: String, _ log: Log, after pause: Duration, fails: Failure? = nil) -> Race<String>.Way {
        {
            log.begun.append(name)
            // Ended, it goes on as one that no longer listens.
            try? await Task.sleep(for: pause)
            if let fails { throw fails }
            return name
        }
    }

    private func race(_ log: Log, headStart: Duration) -> Race<String> {
        Race(headStart: headStart) { log.away.append($0) }
    }

    @Test func theFirstWayIsTakenWhereItAnswersInTime() async throws {
        let log = Log()
        let found = try await race(log, headStart: .milliseconds(400)).run([
            way("own", log, after: .milliseconds(20)), way("through", log, after: .zero),
        ])
        #expect(found == "own" && log.begun == ["own"])
    }

    @Test func theNextWayBeginsAsSoonAsTheFirstFailedOrTookLong() async throws {
        let log = Log()
        let start = ContinuousClock.now
        let failed = try await race(log, headStart: .seconds(20)).run([
            way("own", log, after: .zero, fails: .first), way("through", log, after: .zero),
        ])
        #expect(failed == "through" && start.duration(to: .now) < .seconds(5))
        // One that takes long is not given up: whichever answers first is taken.
        log.begun = []
        let late = try await race(log, headStart: .milliseconds(40)).run([
            way("own", log, after: .milliseconds(300)), way("through", log, after: .seconds(30)),
        ])
        #expect(late == "own" && log.begun == ["own", "through"])
        let other = try await race(log, headStart: .milliseconds(40)).run([
            way("own", log, after: .milliseconds(400)), way("through", log, after: .milliseconds(20)),
        ])
        #expect(other == "through")
        // What the other brings afterwards is put away.
        for _ in 0..<200 where !log.away.contains("own") { try await Task.sleep(for: .milliseconds(10)) }
        #expect(log.away.contains("own"))
    }

    @Test func whereNoneAnswersTheFirstOnesReasonIsSaid() async {
        let log = Log()
        await #expect(throws: Failure.first) {
            try await race(log, headStart: .milliseconds(10)).run([
                way("own", log, after: .milliseconds(80), fails: .first),
                way("through", log, after: .zero, fails: .second),
            ])
        }
        #expect(log.begun == ["own", "through"])
    }

    @Test func whoeverWaitsNoMoreEndsIt() async throws {
        let log = Log()
        let race = race(log, headStart: .seconds(20))
        let waiting = Task { try await race.run([way("own", log, after: .milliseconds(200))]) }
        try await Task.sleep(for: .milliseconds(40))
        waiting.cancel()
        await #expect(throws: CancellationError.self) { try await waiting.value }
        for _ in 0..<200 where log.away.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
        #expect(log.away == ["own"])
    }
}
