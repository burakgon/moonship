import Foundation
import MoonshipBridge
import MoonshipLink
import Network
import SwiftUI
import Testing

@testable import Moonship

@MainActor struct LiveScreensTests {
    private typealias Page = LiveScreensModel.Page
    private let window = SharedSurface(
        id: "window-1", kind: .window, name: "Safari", title: "localhost:5173", width: 1280, height: 800)

    @Test func theListIsNeverTakenForAComputerWithoutAKey() {
        // Paired, and out of reach for a moment: not where to pair it.
        for trouble in [nil, .silent] as [LiveScreensModel.Trouble?] {
            #expect(Page(catalog: nil, paired: true, reachable: false, online: false, trouble: trouble) == .away)
            #expect(Page(catalog: nil, paired: true, reachable: false, online: true, trouble: trouble) == .reading)
        }
        #expect(Page(catalog: nil, paired: false, reachable: false, online: true, trouble: nil) == .unpaired)
        #expect(Page(catalog: .available, paired: false, reachable: true, online: true, trouble: nil) == .unpaired)
    }

    @Test func whatWasListedStaysWhileTheComputerIsSilentOrAway() {
        #expect(Page(catalog: .available, paired: true, reachable: true, online: true, trouble: .silent) == .list)
        #expect(Page(catalog: .available, paired: true, reachable: false, online: false, trouble: nil) == .list)
        // A key it refuses opens none of them any more.
        #expect(Page(catalog: .available, paired: true, reachable: true, online: true, trouble: .refused) == .refused)
    }

    @Test func everyAnswerHasItsPage() {
        #expect(Page(catalog: nil, paired: true, reachable: true, online: true, trouble: nil) == .reading)
        #expect(Page(catalog: nil, paired: true, reachable: true, online: true, trouble: .silent) == .silent)
        // Asked again, it is seen that it is.
        let again = Page(catalog: nil, paired: true, reachable: true, online: true, trouble: .silent, asking: true)
        #expect(again == .reading)
        #expect(Page(catalog: .off, paired: true, reachable: true, online: true, trouble: nil) == .off)
        #expect(Page(catalog: .permission, paired: true, reachable: true, online: true, trouble: nil) == .permission)
        #expect(Page(catalog: .available, paired: true, reachable: true, online: true, trouble: nil) == .list)
        // A Mac whose displays are all off has none to list, and nothing to search.
        let bare = Page(catalog: .available, empty: true, paired: true, reachable: true, online: true, trouble: nil)
        #expect(bare == .nothing)
    }

    @Test func theWordsOfAScreenComeBeforeItsSize() {
        // As narrow as the list beside a picture on an open Duo.
        func height(
            _ name: String, _ type: DynamicTypeSize, title: String = "orbit", width: CGFloat = 300,
            _ pixels: (Int, Int) = (2560, 1440)
        ) -> CGFloat {
            let surface = SharedSurface(
                id: "window-1", kind: .window, name: name, title: title, width: pixels.0, height: pixels.1)
            let row = LiveRow(surface: surface, opens: false).dynamicTypeSize(type)
            return UIHostingController(rootView: row).sizeThatFits(in: CGSize(width: width, height: 1000)).height
        }
        let beside = height("Safari", .large)
        #expect(height("Studio Display", .large) == beside)
        // Under a longer name, a third line. A long title is cut instead.
        #expect(height("Microsoft PowerPoint", .large) > beside + 10)
        let title = "A window's title that is far longer than any list on a phone is wide"
        #expect(height("Safari", .large, title: title) == beside)
        // Under every name at larger text, however short it and its size are.
        for type in [DynamicTypeSize.xLarge, .xxLarge, .xxxLarge] {
            let under = height("Studio Display", type)
            #expect(under > height("Studio Display", type, width: 500) + 10)
            #expect(height("Safari", type, (456, 972)) == under)
        }
    }

    @Test func aPictureThatEndedSaysWhatTheComputerKnowsOfIt() {
        func end(_ answer: Result<ScreenCatalog, any Error>, reachable: Bool = true) -> LiveEnd {
            LiveEnd(of: window.id, answer: answer, reachable: reachable)
        }
        let other = SharedSurface(id: "window-2", kind: .window, name: "Xcode", title: "", width: 1720, height: 1080)
        #expect(end(.success(.init(state: .available, sources: [window, other]))) == .stopped)
        #expect(end(.success(.init(state: .available, sources: [other]))) == .gone)
        #expect(end(.success(.init(state: .off))) == .off)
        #expect(end(.success(.init(state: .permission))) == .permission)
        #expect(end(.failure(LinkFailure.timeout)) == .stopped)
        #expect(end(.failure(LinkFailure.timeout), reachable: false) == .away)
        // The Mac ends a handshake with a key it does not know.
        #expect(end(.failure(NWError.posix(.ENOTCONN))) == .refused)
        // What is done on the Mac brings these back by itself, the others wait for the person.
        for end in [LiveEnd.off, .permission, .gone] { #expect(end.waits) }
        for end in [LiveEnd.stopped, .refused, .away] { #expect(!end.waits) }
    }

    @Test func onlyARealChangeOfShapeStartsThePictureAnew() {
        // A picture is scaled, and its sides are even numbers.
        let header = VideoHeader(width: 1600, height: 1006, rate: 60, allowsInput: true)
        #expect(header.hasShape(width: 1720, height: 1080) && header.hasShape(width: 860, height: 540))
        #expect(!header.hasShape(width: 1720, height: 900) && !header.hasShape(width: 1200, height: 1080))
    }

    @Test func aWindowsPictureIsStartedForWhatWasChosenAlone() {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "host.invalid", user: "test")))
        let model = LiveScreensModel(host: host)
        let idle = model.run(awake: true)
        #expect(!idle.on && idle.viewer == nil && model.ended == nil && !model.isBare)
        // Without a key nothing opens, and nothing is said to have ended.
        model.choose(window)
        #expect(model.choice == nil && model.page == .unpaired)
        model.leave()
        #expect(model.run(awake: true) == idle)
    }

    @Test func wordsForAWindowOutliveItsPage() throws {
        let host = Computer(
            Profile(
                name: "Studio", endpoint: .init(host: "host.invalid", user: "test"),
                installation: Data(repeating: 1, count: 16)))
        host.profile.direct = try DirectAccess.sample("paired", for: host)
        let route = try #require(host.pairedDestinations.first)
        let other = SharedSurface(id: "window-2", kind: .window, name: "Mail", title: "", width: 1280, height: 800)
        let words = FormWords()
        // The page as it is opened, the second time after the app lock.
        func page(_ surface: SharedSurface) -> LiveScreensModel {
            let model = LiveScreensModel(host: host, words: words)
            model.take((ScreenCatalog(state: .available, sources: [window, other]), route))
            #expect(model.draft.isEmpty)
            model.choose(surface)
            return model
        }
        let first = page(window)
        try #require(first.choice != nil)
        first.draft = "ağaç"
        #expect(page(other).draft.isEmpty)
        let next = page(window)
        #expect(next.draft == "ağaç")
        next.draft = ""
        #expect(words[.screen(host.id, window.id)] == nil)
    }

    @Test func wordsForTheMacAreKeptUntilTheyArrive() {
        let playback = LivePlayback()
        // Control ended before they could be sent.
        playback.write("ağaç")
        playback.turnOffInput()
        #expect(!playback.writing && playback.takeUnwritten() == "ağaç")
        #expect(playback.takeUnwritten().isEmpty)
    }
}
