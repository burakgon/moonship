import Foundation
import MoonshipBridge
import MoonshipLink
import Network
import Testing

@testable import Moonship

/// Adding a computer: which step follows what was read or written, that
/// nothing is kept or reached before the person has agreed to it, and what is
/// still there after the way back, another app and the system's own questions.
@MainActor struct AddingTests {
    private static let pin = "SHA256:" + String(repeating: "A", count: 43)
    private static let other = "SHA256:" + String(repeating: "B", count: 42) + "A"
    private nonisolated static let device = Data(repeating: 7, count: 16)

    private func window(_ windows: ProfileWindows = ProfileWindows()) -> Fleet {
        let fleet = Fleet(windows: windows)
        fleet.started = true
        fleet.locked = false
        return fleet
    }

    private func card(host: String = "studio.invalid", pin: String = Self.pin, alternate: String? = nil) throws
        -> Data
    {
        try JSONEncoder().encode(
            Pairing(
                name: "Studio", endpoint: Endpoint(host: host, user: "sam", fingerprints: [pin]), alternate: alternate))
    }

    /// An invitation of an address that no network has.
    private func offer() throws -> Data {
        try LinkInvitation(
            name: "Studio", user: "sam", host: "192.0.2.15", port: 7447, server: Data(repeating: 9, count: 32)
        ).encoded
    }

    /// The same with this many seconds left of its two minutes.
    private func offer(left: Int64) throws -> Data {
        var fields = try #require(try JSONSerialization.jsonObject(with: offer()) as? [String: Any])
        fields["expires"] = Int64(Date.now.timeIntervalSince1970) + left
        return try JSONSerialization.data(withJSONObject: fields)
    }

    /// What the computer of the invitation gives once it was allowed there.
    private func ticket() throws -> LinkTicket {
        let host = Computer(Profile(name: "Studio", endpoint: Endpoint(host: "studio.invalid", user: "sam")))
        return try #require(try DirectAccess.sample("paired", for: host)).ticket
    }

    /// How often a computer was reached.
    private actor Reached {
        private(set) var times = 0
        func again() -> Int {
            times += 1
            return times
        }
    }

    private func until(_ met: () -> Bool, _ place: SourceLocation = #_sourceLocation) async throws {
        for _ in 0..<500 where !met() { try await Task.sleep(for: .milliseconds(10)) }
        try #require(met(), sourceLocation: place)
    }

    // MARK: The ways

    @Test func eachWayHasItsOwnSignInEveryPlace() {
        #expect(AddWay.allCases.count == 4)
        for names in [AddWay.allCases.map(\.row), AddWay.allCases.map(\.item), AddWay.allCases.map(\.symbol)] {
            #expect(Set(names).count == 4)
        }
    }

    @Test func addingOverAPageInASheetLeavesThatPageWhereItIs() throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let page = MoreRoute.direct(UUID())
        fleet.panel = .connections
        fleet.forms.pages.open(page)
        fleet.addComputer(by: .scan)
        #expect(adding.over && fleet.stands(.connections) && fleet.forms.pages.path == [page])
        adding.read(try card(), from: .camera)
        adding.agree(in: fleet)
        let host = try #require(fleet.computers.first)
        #expect(adding.path == [.review, .signIn(host.id)])
        adding.end(with: host, in: fleet)
        #expect(!adding.over && fleet.stands(.connections) && fleet.forms.pages.path == [page])
        // It goes with the sheet it stands over.
        fleet.addComputer(by: .code)
        #expect(adding.over)
        fleet.panel = nil
        #expect(!adding.over)
        // Where none is open it has its own, and goes on in another way there.
        fleet.addComputer(by: .address)
        #expect(!adding.over && fleet.stands(.add(.address)) && adding.way == .address)
        adding.turn(to: .scan)
        #expect(fleet.stands(.add(.address)) && adding.way == .scan)
        adding.end(with: host, in: fleet)
        #expect(fleet.panel == nil)
    }

    // MARK: A code

    @Test func aCodeIsReviewedFirstHoweverItCame() async throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let reached = Reached()
        adding.pair = { _, _ in
            _ = await reached.again()
            throw LinkFailure.timeout
        }
        for data in [try card(), try offer()] {
            let code = try FoundCode(data)
            for source in [Adding.Source.camera, .text, .file] {
                fleet.panel = nil
                fleet.panel = .add(.scan)
                adding.read(data, from: source)
                #expect(adding.path == [.review] && adding.found == code)
                #expect(adding.problem == nil && adding.joining == nil)
            }
        }
        // Back, and looked at again: it was not lost, and nothing else came of it.
        adding.path = []
        #expect(adding.found != nil)
        adding.review()
        #expect(adding.path == [.review])
        try await Task.sleep(for: .milliseconds(50))
        #expect(await reached.times == 0)
        #expect(fleet.computers.isEmpty)
    }

    @Test func whatIsNoCodeStaysOnItsStepAndSaysWhatToDo() throws {
        let adding = Adding()
        var said = Set<String>()
        for source in [Adding.Source.camera, .text, .file] {
            adding.begin(.scan)
            adding.read(Data("https://example.invalid/studio".utf8), from: source)
            #expect(adding.path.isEmpty && adding.found == nil)
            said.insert(try #require(adding.problem))
        }
        // Each says it of where it came from.
        #expect(said.count == 3)
        // An invitation is good for two minutes, however it came.
        for source in [Adding.Source.camera, .text, .file] {
            adding.read(try offer(left: -1), from: source)
            #expect(adding.path.isEmpty && adding.problem == Adding.runOut)
        }
        // What was pasted stands in the field with it, and other words are not blamed for it.
        adding.paste("ssh sam@studio.local")
        #expect(adding.code == "ssh sam@studio.local" && adding.problem != nil && adding.path.isEmpty)
        adding.code += " "
        #expect(adding.problem == nil)
        // More than a code can hold does not stay in the field.
        adding.paste(String(repeating: "x", count: Pairing.byteLimit))
        #expect(adding.code.isEmpty && adding.path.isEmpty)
        #expect(adding.problem == String(localized: "This is too long to be a code. Copy it again on the computer."))
        // A code after all that.
        adding.paste(String(decoding: try card(), as: UTF8.self))
        #expect(adding.path == [.review] && adding.problem == nil)
    }

    @Test func aCardIsAddedOnceAndSignedInToNext() throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        fleet.panel = .add(.code)
        adding.paste(String(decoding: try card(), as: UTF8.self))
        adding.agree(in: fleet)
        let host = try #require(fleet.computers.first)
        #expect(host.state == .login && adding.path == [.review, .signIn(host.id)])
        #expect(host.profile.endpoint.fingerprints == [Self.pin])
        // Back to what the code said, and on again.
        adding.path.removeLast()
        #expect(fleet.stands(.add(.code)))
        adding.agree(in: fleet)
        #expect(fleet.computers.count == 1 && adding.path == [.review, .signIn(host.id)])
        // Where it is reached meanwhile there is nothing left to ask.
        adding.path.removeLast()
        host.state = .online
        adding.agree(in: fleet)
        #expect(fleet.panel == nil && fleet.computers.count == 1)
        host.state = .login
    }

    @Test func aCardGivesASavedComputerItsOtherAddressOnlyWhereThatWasAskedFor() throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let saved = fleet.add(
            Profile(name: "Work", endpoint: Endpoint(host: "studio.invalid", user: "sam", fingerprints: [Self.pin])))
        fleet.panel = .add(.scan)
        let both = try card(alternate: "192.0.2.4")
        adding.read(both, from: .camera)
        adding.agree(in: fleet)
        #expect(saved.profile.alternate.isEmpty)
        adding.read(both, from: .camera)
        guard case .card(let card) = adding.found else {
            Issue.record("It is not a card")
            return
        }
        adding.alternate = fleet.pairingRoute(card)
        adding.agree(in: fleet)
        #expect(saved.profile.alternate == "192.0.2.4" && saved.profile.name == "Work")
        #expect(fleet.computers.count == 1 && adding.problem == nil)
    }

    @Test func aCodeOfAnotherIdentityChangesNothing() async throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let reached = Reached()
        adding.pair = { _, _ in
            _ = await reached.again()
            throw LinkFailure.timeout
        }
        let saved = [
            Profile(name: "Card", endpoint: Endpoint(host: "studio.invalid", user: "sam", fingerprints: [Self.other])),
            Profile(name: "Offer", endpoint: Endpoint(host: "192.0.2.15", user: "sam", fingerprints: [Self.other])),
        ].map { fleet.add($0) }
        let before = saved.map(\.profile)
        for data in [try card(), try offer()] {
            fleet.panel = .add(.scan)
            adding.read(data, from: .camera)
            // It is agreed to all the same: the page asks for something else.
            adding.agree(in: fleet)
            #expect(adding.path == [.review] && adding.joining == nil && adding.problem != nil)
        }
        try await Task.sleep(for: .milliseconds(50))
        #expect(await reached.times == 0)
        #expect(saved.map(\.profile) == before && fleet.computers.count == 2)
    }

    @Test func aComputerThatWasNeverReachedIsKnownByItsCode() throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let host = fleet.add(Profile(name: "Work", endpoint: Endpoint(host: "studio.invalid", user: "sam")))
        #expect(host.profile.unmet)
        fleet.panel = .add(.scan)
        adding.read(try card(), from: .camera)
        adding.agree(in: fleet)
        #expect(fleet.computers.count == 1 && host.profile.endpoint.fingerprints == [Self.pin])
        #expect(host.profile.name == "Work" && !host.profile.unmet)
        // The same of an invitation.
        let direct = fleet.add(Profile(name: "Desk", endpoint: Endpoint(host: "192.0.2.15", user: "sam")))
        guard case .offer(let offer) = try FoundCode(offer()), case .saved(let match) = fleet.invitationMatch(offer)
        else {
            Issue.record("It is not known by its address")
            return
        }
        #expect(match === direct)
        direct.profile.endpoint.fingerprints = [Self.other]
        #expect(throws: BridgeFailure.self) { try fleet.invitationTarget(offer) }
    }

    @Test func aComputerReachedByDirectAloneHasNoOtherIdentityOverSSH() throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        var profile = Profile(name: "Work", endpoint: Endpoint(host: "studio.invalid", user: "sam"))
        profile.installation = Self.device
        let host = fleet.add(profile)
        fleet.panel = .add(.scan)
        // Its keys can be compared with nothing: they say nothing against it,
        // and nothing of the code is taken, no address either.
        adding.read(try card(alternate: "192.0.2.4"), from: .camera)
        guard case .card(let card) = adding.found, case .saved(let match) = fleet.pairingMatch(card) else {
            Issue.record("It is not known by its address")
            return
        }
        #expect(match === host && fleet.pairingRoute(card) == nil)
        host.state = .online
        adding.agree(in: fleet)
        // That a person added it is all that is new, and is told there.
        profile.phone = Acquaintance(joins: true)
        #expect(fleet.panel == nil && fleet.computers.count == 1 && host.profile == profile)
        host.state = .login
    }

    // MARK: A computer that was sent to this phone

    @Test func aComputerThatWasSentIsAddedByThePersonAlone() throws {
        let delivery = Delivery(file: URL.temporaryDirectory.appending(path: UUID().uuidString))
        let fleet = window(ProfileWindows(delivery: delivery))
        defer {
            fleet.shutdown()
            try? FileManager.default.removeItem(at: delivery.file)
        }
        let adding = fleet.adding
        var waits: Bool { FileManager.default.fileExists(atPath: delivery.file.path) }
        fleet.lookForDelivered(starting: true)
        #expect(fleet.panel == nil && fleet.delivered == nil)
        // On a new phone it is looked at right away, and nothing is taken of it.
        try card(alternate: "192.0.2.4").write(to: delivery.file)
        fleet.lookForDelivered(starting: true)
        #expect(fleet.stands(.add(.code)) && adding.sent && adding.found?.name == "Studio" && adding.path.isEmpty)
        #expect(fleet.computers.isEmpty && waits)
        // Closed it waits, and does not come again by itself.
        fleet.panel = nil
        fleet.lookForDelivered()
        fleet.lookForDelivered(starting: true)
        #expect(fleet.panel == nil && fleet.delivered != nil && fleet.computers.isEmpty && waits)
        // Another way that is taken meanwhile is its own.
        fleet.addComputer(by: .address)
        #expect(!adding.sent && adding.found == nil)
        fleet.panel = nil
        fleet.reviewDelivered()
        adding.agree(in: fleet)
        let host = try #require(fleet.computers.first)
        #expect(fleet.computers.count == 1 && host.state == .login && adding.path == [.signIn(host.id)])
        #expect(host.profile.mode == .moonship && host.profile.alternate == "192.0.2.4")
        #expect(host.profile.endpoint.fingerprints == [Self.pin])
        #expect(fleet.delivered == nil && !waits)
        // Sent once more there is nothing to ask: it is brought in front.
        fleet.panel = nil
        host.profile.name = "My desk"
        try card().write(to: delivery.file)
        fleet.lookForDelivered(starting: true)
        #expect(fleet.panel == nil && fleet.delivered == nil && !waits && fleet.current === host)
        #expect(fleet.computers.count == 1 && host.profile.name == "My desk")
    }

    @Test func aComputerThatWasSentDoesNotComeOverWhatIsWritten() throws {
        let delivery = Delivery(file: URL.temporaryDirectory.appending(path: UUID().uuidString))
        let fleet = window(ProfileWindows(delivery: delivery))
        defer {
            fleet.shutdown()
            try? FileManager.default.removeItem(at: delivery.file)
        }
        // A shell at the same address is another computer.
        fleet.add(Profile(name: "Shell", endpoint: Endpoint(host: "studio.invalid", user: "sam"), mode: .shell))
        let before = fleet.computers.map(\.profile)
        fleet.compactColumn = .sidebar
        #expect(!fleet.welcomes)
        try card().write(to: delivery.file)
        // The app came to the front again: it waits in the list.
        fleet.lookForDelivered()
        #expect(fleet.panel == nil && fleet.delivered?.name == "Studio")
        // A session is in front as the app starts, or a sheet is.
        fleet.compactColumn = .detail
        fleet.lookForDelivered(starting: true)
        #expect(fleet.panel == nil)
        fleet.compactColumn = .sidebar
        fleet.panel = .add(.address)
        fleet.adding.profile.endpoint.host = "atlas.local"
        fleet.lookForDelivered(starting: true)
        #expect(!fleet.adding.sent && fleet.adding.profile.endpoint.host == "atlas.local")
        fleet.panel = nil
        // On the list, before anything was done there, it is shown.
        fleet.lookForDelivered(starting: true)
        #expect(fleet.stands(.add(.code)) && fleet.adding.sent)
        // Not wanted, it is not asked about again.
        fleet.refuseDelivered()
        #expect(fleet.panel == nil && fleet.delivered == nil)
        #expect(!FileManager.default.fileExists(atPath: delivery.file.path))
        #expect(fleet.computers.map(\.profile) == before)
    }

    @Test func aComputerThatWasSentTakesNoOtherOnesPlace() throws {
        let delivery = Delivery(file: URL.temporaryDirectory.appending(path: UUID().uuidString))
        let fleet = window(ProfileWindows(delivery: delivery))
        defer {
            fleet.shutdown()
            try? FileManager.default.removeItem(at: delivery.file)
        }
        let saved = fleet.add(
            Profile(name: "Work", endpoint: Endpoint(host: "studio.invalid", user: "sam", fingerprints: [Self.other])))
        let before = saved.profile
        try card().write(to: delivery.file)
        fleet.lookForDelivered(starting: true)
        fleet.adding.agree(in: fleet)
        #expect(fleet.adding.problem != nil && fleet.delivered != nil)
        #expect(saved.profile == before && fleet.computers.count == 1)
        // Another one is sent before that is answered: it is not lost with it.
        try card(host: "atlas.invalid").write(to: delivery.file)
        fleet.refuseDelivered()
        fleet.lookForDelivered()
        #expect(fleet.delivered?.endpoint.host == "atlas.invalid" && fleet.panel == nil)
        // What is no computer is said as the app starts, and stays.
        try Data("{}".utf8).write(to: delivery.file)
        fleet.lookForDelivered()
        #expect(fleet.notice == nil)
        fleet.lookForDelivered(starting: true)
        #expect(fleet.notice != nil && FileManager.default.fileExists(atPath: delivery.file.path))
        #expect(saved.profile == before && fleet.computers.count == 1)
    }

    // MARK: The six digits

    @Test func aPairingKeepsNothingBeforeTheComputerAllowedIt() async throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let given = try ticket()
        let (allowed, allow) = AsyncStream.makeStream(of: Void.self)
        adding.pair = { _, show in
            await show("482913")
            for await _ in allowed { break }
            return (given, Self.device)
        }
        fleet.panel = .add(.scan)
        adding.read(try offer(), from: .camera)
        adding.agree(in: fleet)
        #expect(adding.path == [.review, .confirm] && adding.joining == .reaching)
        try await until { adding.joining == .asks("482913") }
        #expect(fleet.computers.isEmpty)
        allow.yield()
        try await until { fleet.panel == nil }
        let host = try #require(fleet.computers.first)
        #expect(fleet.computers.count == 1 && fleet.current === host)
        #expect(host.profile.directAccess?.ticket == given && host.profile.installation == Self.device)
        // The digits stand there until the sheet is away.
        #expect(adding.joining == .asks("482913"))
    }

    @Test func aPairingThatWasLeftHasNoSay() async throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let given = try ticket()
        let reached = Reached()
        let (allowed, allow) = AsyncStream.makeStream(of: Void.self)
        adding.pair = { _, show in
            if await reached.again() > 1 { await show("482913") }
            // Allowed there although it was let go of here.
            await Task.detached { for await _ in allowed { break } }.value
            return (given, Self.device)
        }
        fleet.panel = .add(.scan)
        adding.read(try offer(), from: .camera)
        // Back before it has answered: the same code is still good.
        adding.agree(in: fleet)
        while await reached.times == 0 { try await Task.sleep(for: .milliseconds(10)) }
        adding.path.removeLast()
        #expect(adding.joining == nil && adding.useless == nil)
        allow.yield()
        // Back from its digits: it has given its code up.
        adding.agree(in: fleet)
        try await until { adding.joining == .asks("482913") }
        adding.path.removeLast()
        #expect(adding.joining == nil && adding.spent && adding.found != nil)
        // It says so, and not that its time was over.
        #expect(adding.useless != nil && adding.useless != Adding.runOut)
        allow.yield()
        try await Task.sleep(for: .milliseconds(100))
        #expect(fleet.computers.isEmpty && fleet.stands(.add(.scan)) && adding.path == [.review])
        // Another code begins at the first step.
        adding.anew()
        #expect(adding.path.isEmpty && adding.found == nil && !adding.spent && adding.code.isEmpty)
    }

    @Test func aCodeThatRunsOutWhileItIsLookedAtSaysSo() async throws {
        let adding = Adding()
        adding.begin(.scan)
        adding.read(try offer(left: 2), from: .camera)
        #expect(adding.path == [.review] && adding.useless == nil)
        await adding.watch()
        #expect(adding.useless == Adding.runOut && adding.path == [.review])
        // A computer's card has no such time.
        adding.read(try card(), from: .camera)
        await adding.watch()
        #expect(adding.found != nil && adding.useless == nil)
    }

    @Test func aPairingThatFailsSaysWhatCanBeDone() {
        let name = "Studio"
        func said(_ error: any Error, answered: Bool = false, good: Bool = true) -> Adding.Joining {
            Adding.failure(error, of: name, answered: answered, good: good)
        }
        // It was not reached: once more with the same code.
        let silent = Adding.Joining.failed(String(localized: "\(name) did not answer."), again: true, silent: true)
        for error in [LinkFailure.timeout, NWError.posix(.EHOSTUNREACH), LinkFailure.disconnected] as [any Error] {
            #expect(said(error) == silent)
            // After its two minutes another one is needed.
            #expect(said(error, good: false) == .failed(Adding.runOut, again: false))
        }
        // It has answered, and gives its code up with the connection.
        #expect(
            said(LinkFailure.disconnected, answered: true)
                == .failed(String(localized: "\(name) did not allow it, or was cut off."), again: false))
        #expect(
            said(LinkFailure.rejected) == .failed(String(localized: "\(name) did not take this code."), again: false))
        #expect(
            said(LinkFailure.untrusted)
                == .failed(String(localized: "What answered there is not \(name)."), again: false))
        #expect(said(LinkFailure.expired) == .failed(Adding.runOut, again: false))
        for error in [BridgeFailure.changedDevice, .remote("Why")] {
            guard case .failed(_, again: false, silent: false) = said(error, answered: true) else {
                Issue.record("\(error) can be tried again")
                continue
            }
        }
    }

    @Test func aPairingThatWasNotAnsweredCanBeTriedAgain() async throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let reached = Reached()
        adding.pair = { _, show in
            guard await reached.again() > 1 else { throw LinkFailure.timeout }
            await show("482913")
            throw LinkFailure.disconnected
        }
        fleet.panel = .add(.scan)
        adding.read(try offer(), from: .camera)
        adding.agree(in: fleet)
        try await until { if case .failed(_, again: true, silent: true) = adding.joining { true } else { false } }
        #expect(!adding.spent && adding.path == [.review, .confirm])
        adding.again(in: fleet)
        try await until { if case .failed(_, again: false, silent: _) = adding.joining { true } else { false } }
        #expect(adding.spent && fleet.computers.isEmpty)
        #expect(await reached.times == 2)
    }

    @Test func theSystemsQuestionIsNoAnswerOfTheComputers() async throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let reached = Reached()
        let (blocked, fail) = AsyncStream.makeStream(of: Void.self)
        adding.pair = { _, show in
            guard await reached.again() > 1 else {
                for await _ in blocked { break }
                throw LinkFailure.timeout
            }
            await show("482913")
            try await Task.sleep(for: .seconds(60))
            throw LinkFailure.timeout
        }
        fleet.panel = .add(.scan)
        adding.read(try offer(), from: .camera)
        adding.agree(in: fleet)
        // Whether the local network may be used is asked over the app.
        adding.scene(.inactive)
        fail.yield()
        try await Task.sleep(for: .milliseconds(100))
        #expect(adding.joining == .reaching)
        adding.scene(.active)
        try await until { adding.joining == .asks("482913") }
        #expect(await reached.times == 2)
    }

    @Test func behindAnotherAppNoComputerIsKeptWaiting() async throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let reached = Reached()
        adding.pair = { _, show in
            if await reached.again() > 1 { await show("482913") }
            try await Task.sleep(for: .seconds(60))
            throw LinkFailure.timeout
        }
        fleet.panel = .add(.scan)
        adding.read(try offer(), from: .camera)
        adding.agree(in: fleet)
        #expect(adding.joining == .reaching)
        adding.scene(.background)
        // It had not answered yet: the same code is still good.
        guard case .failed(_, again: true, silent: false) = adding.joining else {
            Issue.record("It cannot be tried again")
            return
        }
        #expect(!adding.spent && adding.found != nil && adding.path == [.review, .confirm])
        adding.scene(.active)
        adding.again(in: fleet)
        try await until { adding.joining == .asks("482913") }
        adding.scene(.background)
        guard case .failed(_, again: false, silent: false) = adding.joining else {
            Issue.record("Its code was not given up")
            return
        }
        #expect(adding.spent && fleet.computers.isEmpty)
    }

    // MARK: An address

    @Test func anAddressIsAddedOnceAndChangedAfterTheWayBack() throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        fleet.panel = .add(.address)
        // Not written yet is no mistake before it was tried.
        #expect(!adding.asked)
        #expect(adding.add(in: fleet) == .address && adding.asked && fleet.computers.isEmpty)
        adding.profile.endpoint.host = " studio.invalid "
        #expect(adding.add(in: fleet) == .account)
        adding.profile.endpoint.user = "sam"
        adding.port = "70000"
        #expect(adding.add(in: fleet) == .port && adding.path.isEmpty && fleet.computers.isEmpty)
        adding.port = "22"
        #expect(adding.add(in: fleet) == nil)
        let host = try #require(fleet.computers.first)
        #expect(host.profile.name == "studio.invalid" && host.profile.endpoint.host == "studio.invalid")
        #expect(host.state == .login && adding.path == [.signIn(host.id)] && fleet.current === host)
        // Back, for another account: it is the same computer.
        host.profile.endpoint.fingerprints = [Self.pin]
        adding.path = []
        #expect(adding.profile.endpoint.user == "sam" && adding.known(in: fleet) == nil)
        adding.profile.endpoint.user = "alex"
        adding.add(in: fleet)
        #expect(fleet.computers.count == 1 && host.profile.endpoint.user == "alex")
        #expect(host.profile.endpoint.fingerprints == [Self.pin] && adding.path == [.signIn(host.id)])
        // At another address it need not be the one whose key was trusted.
        adding.path = []
        adding.profile.endpoint.host = "atlas.invalid"
        adding.add(in: fleet)
        #expect(fleet.computers.count == 1 && host.profile.endpoint.host == "atlas.invalid")
        #expect(host.profile.endpoint.fingerprints.isEmpty)
    }

    @Test func aComputerThatIsThereIsNotAddedASecondTime() {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        let saved = fleet.add(Profile(name: "Work", endpoint: Endpoint(host: "studio.invalid", user: "sam")))
        fleet.panel = .add(.address)
        adding.profile.endpoint = Endpoint(host: "studio.invalid", user: "sam")
        #expect(adding.add(in: fleet) == nil)
        #expect(fleet.computers.count == 1 && adding.path.isEmpty && adding.known(in: fleet) === saved)
        // Another account on it is another one.
        adding.profile.endpoint.user = "alex"
        #expect(adding.known(in: fleet) == nil && adding.add(in: fleet) == nil)
        #expect(fleet.computers.count == 2 && adding.path.count == 1)
    }

    @Test func oneThatWasFoundHasItsAddressWrittenAndNothingElse() throws {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        fleet.panel = .add(.nearby)
        adding.choose(ComputerHint(name: "Studio", address: "studio.local", coded: true))
        #expect(adding.path == [.address] && adding.profile.endpoint.host == "studio.local")
        #expect(adding.coded == "Studio" && adding.profile.endpoint.user.isEmpty && fleet.computers.isEmpty)
        // Another one: the account that was written is kept.
        adding.path = []
        adding.profile.endpoint.user = "sam"
        adding.choose(ComputerHint(name: "Atlas", address: "atlas.local", port: 2222, shell: true))
        #expect(adding.port == "2222" && adding.profile.mode == .shell && adding.coded == nil)
        #expect(adding.profile.endpoint.user == "sam")
        #expect(adding.add(in: fleet) == nil)
        let host = try #require(fleet.computers.first)
        #expect(adding.path == [.address, .signIn(host.id)])
        // All the way back to the list, and another: that is a second computer.
        adding.path = []
        adding.choose(ComputerHint(name: "Studio", address: "studio.local"))
        #expect(adding.port == "22" && adding.profile.endpoint.user == "sam" && adding.added == nil)
        #expect(adding.add(in: fleet) == nil && fleet.computers.count == 2)
        #expect(host.profile.endpoint.host == "atlas.local")
    }

    @Test func whatWasWrittenStaysUntilItIsUsedOrPutAway() {
        let fleet = window()
        defer { fleet.shutdown() }
        let adding = fleet.adding
        fleet.panel = .add(.address)
        #expect(!adding.holds)
        adding.profile.endpoint.host = "studio.local"
        adding.port = "2222"
        adding.code = "abc"
        #expect(adding.holds)
        // An alert that is opened closes the sheet.
        fleet.panel = nil
        fleet.panel = .add(.address)
        #expect(adding.profile.endpoint.host == "studio.local" && adding.port == "2222" && adding.code == "abc")
        // Its own button puts it away, though not in sight.
        adding.putAway(in: fleet)
        fleet.panel = nil
        #expect(adding.profile.endpoint.host == "studio.local")
        fleet.panel = .add(.address)
        #expect(!adding.written && adding.port == "22" && adding.code.isEmpty && !adding.holds)
    }

    @Test func eachMistakeInAnAddressIsSaidOfItsField() {
        let fields: [Profile.SaveIssue: ConnectionField?] = [
            .address: .address, .malformedAddress: .address, .account: .user, .malformedAccount: .user, .port: .port,
            .session: .session, .alternate: nil, .proxy: nil, .jump: nil,
        ]
        for (issue, field) in fields {
            #expect(issue.field == field)
            #expect(issue.missing == [.address, .account].contains(issue))
        }
        var form = Profile(name: "", endpoint: Endpoint(host: "", user: ""), alternate: "two words")
        // What is still to be written does not hide what is wrong elsewhere.
        #expect(form.saveIssue == .address && !form.validAlternate)
        form.alternate = " studio.local "
        #expect(form.validAlternate)
    }

    // MARK: Signing in

    @Test func aSignInSaysHowItGoes() {
        func stand(_ state: ConnectionState, _ detail: String? = nil, tried: Bool = true) -> SignInStand {
            SignInStand(state, detail: detail, tried: tried)
        }
        #expect(stand(.login) == .quiet && stand(.login, "Why", tried: false) == .quiet)
        #expect(stand(.login, "Why") == .refused)
        #expect(stand(.dialing) == .reaching && stand(.dialing, "Why") == .silent && stand(.suspended) == .silent)
        #expect(stand(.dialing, tried: false) == .quiet)
        // Why it is not tried any more is always said.
        #expect(stand(.stopped("Why"), tried: false) == .stopped("Why"))
        #expect(stand(.verify("key")) == .quiet)
        #expect(SignInStand.reaching.busy && SignInStand.silent.busy && !SignInStand.refused.busy)
    }

    @Test func onlyTheKeyThatIsShownNowCanBeTrustedAndOnlyTheFirst() {
        let fleet = window()
        defer { fleet.shutdown() }
        let host = fleet.add(Profile(name: "Studio", endpoint: Endpoint(host: "studio.invalid", user: "sam")))
        host.trust(Self.pin)
        #expect(host.profile.endpoint.fingerprints.isEmpty)
        host.state = .verify(Self.pin)
        host.trust(Self.other)
        #expect(host.profile.endpoint.fingerprints.isEmpty)
        host.trust(Self.pin)
        #expect(host.profile.endpoint.fingerprints == [Self.pin] && host.state == .login)
        // One that is known by a key has no second first connection.
        host.state = .verify(Self.other)
        host.trust(Self.other)
        #expect(host.profile.endpoint.fingerprints == [Self.pin])
    }

    @Test func aKeyIsComparedWithTheFileOfItsKind() {
        #expect(HostKeyKind("ssh-ed25519").command == "ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub")
        #expect(HostKeyKind("ecdsa-sha2-nistp256").file == "ssh_host_ecdsa_key.pub")
        #expect(HostKeyKind("ssh-rsa").file == "ssh_host_rsa_key.pub")
    }

    // MARK: Nearby

    @Test func aComputerNearbyIsOneRowThatStaysWhereItIs() {
        let nearby = Nearby()
        nearby.settle()
        #expect(nearby.silent && nearby.offers.isEmpty)
        nearby.add(.ssh, "Atlas", "local.")
        nearby.add(.moonship, "Studio", "local.")
        #expect(!nearby.silent && nearby.offers[1].coded)
        nearby.add(.ssh, "Studio", "local.")
        #expect(nearby.offers.map(\.name) == ["Atlas", "Studio"])
        #expect(!nearby.offers[0].direct && nearby.offers[1].direct && !nearby.offers[1].coded)
        // One that goes leaves its row, and has it again.
        nearby.remove(.ssh, "Atlas", "local.")
        #expect(nearby.offers.map(\.name) == ["Atlas", "Studio"] && nearby.offers[0].gone)
        nearby.settle()
        #expect(nearby.offers[0].gone && !nearby.offers[1].gone && !nearby.silent)
        nearby.add(.ssh, "Atlas", "local.")
        #expect(!nearby.offers[0].gone && nearby.offers.count == 2)
        // A name that does not read as what it is.
        nearby.add(.ssh, "\u{202e}oidutS", "local.")
        #expect(nearby.offers.count == 2)
    }
}
