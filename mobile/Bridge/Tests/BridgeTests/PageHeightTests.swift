import Foundation
import Testing

@testable import MoonshipBridge

@Suite struct PageHeightTests {
    private let begin = ContinuousClock.now

    @Test func itIsNoLowerAndNoHigherThanAPageMayBe() {
        for (told, stands) in [(12.0, 80.0), (358.2, 359), (9000, 1600)] {
            var height = PageHeight()
            #expect(height.stands == nil && height.take(told, at: begin) && height.stands == stands, "\(told)")
        }
        for told in [0, -4, .infinity, .nan] {
            var height = PageHeight(300)
            #expect(!height.take(told, at: begin) && height.stands == 300, "\(told)")
        }
        #expect(PageHeight(4000).stands == 1600)
    }

    /// One whose parts are higher than itself by a little would grow for ever.
    @Test func oneThatGrowsWithItselfStopsAndMayStillShrink() {
        var height = PageHeight()
        var now = begin
        for step in 0..<40 {
            now += .milliseconds(60)
            _ = height.take(200 + 20 * Double(step), at: now)
        }
        // The first is where it stands, ten more are taken.
        #expect(height.stands == 400)
        now += .milliseconds(60)
        #expect(height.take(120, at: now) && height.stands == 120)
        // What grows and shrinks by turns, faster than one can look, is held at its lowest.
        for _ in 0..<20 {
            now += .milliseconds(60)
            _ = height.take(500, at: now)
            _ = height.take(120, at: now)
        }
        #expect(height.stands == 120)
    }

    /// What a person opens in it a while later has its room.
    @Test func whatIsOpenedLaterHasItsRoom() {
        var height = PageHeight(200)
        var now = begin
        for step in 1...15 {
            now += .seconds(1)
            let grew = height.take(200 + 40 * Double(step), at: now)
            #expect(grew)
        }
        #expect(height.stands == 800)
    }
}
