import Foundation
import MoonshipLink
import Testing
import UIKit

@testable import Moonship

@MainActor struct LivePointerTests {
    @Test func unansweredCommandsAreNeverReportedAsViewOnly() {
        #expect(LivePlayback.ControlNotice.interruption(unanswered: true) == .unconfirmed)
        #expect(LivePlayback.ControlNotice.interruption(unanswered: false) == .stopped)
    }

    @Test func fitAndFillKeepAspectAndRespectThePinchLimit() {
        let fill = LiveFraming(fill: true)
        let fit = LiveFraming()
        let size = CGSize(width: 320, height: 640)
        for content in [CGSize(width: 320, height: 180), CGSize(width: 240, height: 640)] {
            let zoom = fill.scale(view: size, fitted: content, limit: 6)
            #expect(content.width * zoom >= size.width && content.height * zoom >= size.height)
            #expect(content.width * zoom == size.width || content.height * zoom == size.height)
            #expect(fit.scale(view: size, fitted: content, limit: 6) == 1)
        }
        #expect(fill.scale(view: size, fitted: .init(width: 320, height: 1), limit: 6) == 6)
        #expect(fill.scale(view: size, fitted: .zero, limit: 6) == 1)
    }

    @Test func zoomedPictureKeepsItsPointOfInterestDuringResizing() {
        let focus = LiveFocus(
            view: .init(width: 400, height: 240), content: .init(width: 800, height: 600),
            offset: .init(x: 360, y: 90), zoom: 2)
        #expect(focus.zoom == 2)
        #expect(focus.point == CGPoint(x: 0.7, y: 0.35))
        #expect(
            focus.offset(view: .init(width: 300, height: 200), content: .init(width: 600, height: 400))
                == CGPoint(x: 270, y: 40))
        #expect(
            focus.offset(view: .init(width: 900, height: 300), content: .init(width: 600, height: 240))
                == CGPoint(x: -150, y: -30))
        let reset = LiveFocus(view: .zero, content: .init(width: 900, height: 640), offset: .zero, zoom: 3)
        #expect(reset.zoom == 1 && reset.point == CGPoint(x: 0.5, y: 0.5))
    }

    @Test func aPictureThatComesBackIsSeenWhereItWas() {
        let view = LiveCanvas.Viewport()
        view.frame = CGRect(x: 0, y: 0, width: 400, height: 400)
        func show(_ width: Int, _ height: Int, _ fit: LiveFraming) {
            view.configure(
                LiveCanvas(
                    renderer: LiveRenderer(),
                    header: VideoHeader(width: width, height: height, rate: 60, allowsInput: true), controlling: false,
                    drag: false, fit: fit, pointer: nil, send: { _ in }, tapped: {}))
            view.layoutIfNeeded()
        }
        let fit = LiveFraming()
        show(1600, 1000, fit)
        #expect(view.zoomScale == 1)
        view.setZoomScale(3, animated: false)
        view.contentOffset = CGPoint(x: 640, y: 210)
        // For another quality, or after a break.
        show(960, 600, fit)
        #expect(abs(view.zoomScale - 3) < 0.01)
        #expect(abs(view.contentOffset.x - 640) < 1 && abs(view.contentOffset.y - 210) < 1)
        // Of another shape, or asked to fit, it is seen whole.
        show(900, 1100, fit)
        #expect(view.zoomScale == 1)
        view.setZoomScale(2, animated: false)
        show(900, 1100, LiveFraming())
        #expect(view.zoomScale == 1)
    }

    /// A window as wide as a Mac's, a phone's tall one, a strip and a column.
    private let shapes = [
        CGSize(width: 1280, height: 800), CGSize(width: 456, height: 972), CGSize(width: 3440, height: 400),
        CGSize(width: 300, height: 2000),
    ]
    /// The foot's height with a button or a row, and with the field over it.
    private let foot: CGFloat = 45
    private let field: CGFloat = 116

    @Test func whileTypingTheFieldTakesTheSpaceNextToAWidePicture() throws {
        let wide = CGSize(width: 624, height: 176)
        let phone = CGSize(width: 375, height: 290)
        let fold = try #require(
            DisplayDivision(
                frame: CGRect(x: 301, y: 0, width: 8, height: 176), in: wide, minimum: CGSize(width: 228, height: 100)))
        for source in shapes {
            for division in [nil, fold] {
                let width = LiveFrames.footWidth(size: wide, division: division, typing: true)
                let frames = LiveFrames(
                    size: wide, division: division, source: source, foot: field, pad: false, typing: true)
                #expect(frames.foot.width == width && width >= 264 && frames.foot.maxY == wide.height)
                #expect(!frames.foot.intersects(frames.picture) && frames.picture.height == wide.height)
                #expect(frames.pad == nil)
                if division != nil { #expect(frames.picture.maxX <= 301 && frames.foot.minX >= 309) }
            }
            let small = LiveFrames(
                size: phone, division: nil, source: source, foot: field, pad: false, typing: true)
            #expect(small.foot.width == phone.width && small.picture.width == phone.width)
            #expect(small.picture.maxY == small.foot.minY && small.foot.maxY == phone.height)
        }
        for wanted in [nil, false, true] as [Bool?] {
            #expect(!LiveFrames.hasPad(size: wide, division: fold, wanted: wanted, typing: true))
        }
    }

    @Test func thePointerFollowsTheSamePathAtEachQuality() throws {
        let size = CGSize(width: 1600, height: 1000)
        var a = LivePointerMotion()
        var b = LivePointerMotion()
        for step in [CGSize(width: 6, height: -18), CGSize(width: 34, height: 90), CGSize(width: -17, height: 8)] {
            let fullValue = a.move(step, interval: 0.02, size: size)
            let full = try #require(fullValue)
            let halfValue = b.move(step, interval: 0.02, size: .init(width: 800, height: 500))
            let half = try #require(halfValue)
            #expect(full == half)
            #expect(full.kind == .move && full.valid)
        }
        let cornerValue = a.move(.init(width: -9999, height: 9999), interval: 0.01, size: size)
        let corner = try #require(cornerValue)
        #expect(corner.x == 0 && corner.y == 1 && corner.valid)
        let saved = a.point
        a.place(.init(x: CGFloat.nan, y: 0.7))
        #expect(a.point == saved)
    }

    @Test func cancelledGesturesNeverCompleteAnOldDrag() throws {
        var motion = LivePointerMotion()
        let step = CGSize(width: 76, height: 0)
        let size = CGSize(width: 1024, height: 600)
        motion.down()
        #expect(motion.move(step, interval: 0.4, size: size) == nil)
        #expect(motion.scroll(step) == nil)
        motion.cancel()
        #expect(motion.up() == nil)
        let start = motion.point
        motion.down()
        #expect(motion.move(step, interval: 0.2, size: size) == nil)
        let packetValue = motion.up()
        let packet = try #require(packetValue)
        #expect(packet.kind == .drag && packet.valid)
        #expect(packet.x == start.x && packet.y == start.y)
        #expect(packet.dx == motion.point.x && packet.dy == motion.point.y)
        #expect(motion.up() == nil)
    }

    @Test func fractionalScrollSurvivesUntilTheNextPixel() {
        var pointer = LivePointerMotion()
        var travelled: Double = 0
        for _ in 0..<100 {
            if let packet = pointer.scroll(.init(width: 0, height: -0.08)) {
                #expect(packet.kind == .scroll && packet.valid)
                travelled += packet.dy
            }
        }
        #expect(travelled == -8)
        #expect(pointer.scroll(.init(width: 0, height: CGFloat.infinity)) == nil)
        #expect(pointer.scroll(.init(width: 3900, height: -2000))?.valid == true)
    }

    @Test func nothingStraddlesAnActiveHinge() throws {
        let size = CGSize(width: 960, height: 680)
        for gap in [CGRect(x: 467, y: 0, width: 2, height: 680), CGRect(x: 0, y: 302, width: 960, height: 3)] {
            let fold = try #require(DisplayDivision(frame: gap, in: size, minimum: CGSize(width: 228, height: 170)))
            for source in shapes {
                for pad in [false, true] {
                    let frames = LiveFrames(
                        size: size, division: fold, source: source, foot: foot, pad: pad, typing: false)
                    let notice = frames.noticed(40, source: source)
                    // What was said stands in the half that is touched.
                    if !pad { #expect(notice.picture == frames.picture) }
                    let parts = [notice.picture, frames.foot, notice.notice] + (frames.pad.map { [$0] } ?? [])
                    for part in parts {
                        #expect(!part.intersects(gap) && CGRect(origin: .zero, size: size).contains(part))
                    }
                    #expect(!frames.picture.intersects(frames.foot))
                    if let pad = frames.pad {
                        #expect(!pad.intersects(frames.picture) && !pad.intersects(frames.foot))
                        #expect(pad.width >= 228 && pad.height >= 170)
                    }
                }
            }
            // The posture gives the pad, until the person chose.
            #expect(LiveFrames.hasPad(size: size, division: fold, wanted: nil, typing: false))
            #expect(!LiveFrames.hasPad(size: size, division: fold, wanted: false, typing: false))
            #expect(!LiveFrames.hasPad(size: size, division: nil, wanted: nil, typing: false))
        }
    }

    @Test func aPadLeavesThePictureRoomOnEveryScreen() throws {
        let sizes = [
            CGSize(width: 393, height: 660), CGSize(width: 466, height: 600), CGSize(width: 680, height: 397),
            CGSize(width: 320, height: 420), CGSize(width: 951, height: 580), CGSize(width: 669, height: 860),
        ]
        for size in sizes {
            #expect(LiveFrames.hasPad(size: size, division: nil, wanted: true, typing: false))
            for source in shapes {
                let frames = LiveFrames(
                    size: size, division: nil, source: source, foot: foot, pad: true, typing: false)
                let pad = try #require(frames.pad)
                #expect(pad.height >= 150 && CGRect(origin: .zero, size: size).contains(pad))
                #expect(!pad.intersects(frames.picture) && !pad.intersects(frames.foot))
                // A strip needs no more height than it has.
                let natural = frames.picture.width * source.height / source.width
                #expect(frames.picture.height >= min(160, natural.rounded(.down)))
            }
        }
        // Too low for both: the picture keeps it all.
        let low = CGSize(width: 375, height: 290)
        #expect(!LiveFrames.hasPad(size: low, division: nil, wanted: true, typing: false))
        // Side by side the two are as wide as each other, and stand in from
        // the edges as the foot under them does.
        let wide = CGSize(width: 867, height: 520)
        let frames = LiveFrames(
            size: wide, division: nil, source: shapes[0], foot: foot, pad: true, typing: false)
        let pad = try #require(frames.pad)
        #expect(frames.picture.minX == Measure.edge && pad.maxX == wide.width - Measure.edge)
        #expect(frames.picture.width == pad.width && pad.minX - frames.picture.maxX >= LiveFrames.between)
    }

    @Test func aNoticeNeverCoversThePicture() {
        for (width, height) in [(393.0, 660.0), (466, 600), (951, 580)] {
            let size = CGSize(width: width, height: height)
            for source in shapes {
                for typing in [false, true] {
                    let frames = LiveFrames(
                        size: size, division: nil, source: source, foot: foot, pad: false, typing: typing)
                    let (picture, notice) = frames.noticed(52, source: source)
                    let scale = min(picture.width / source.width, picture.height / source.height)
                    let shown = CGRect(
                        x: picture.midX - source.width * scale / 2, y: picture.midY - source.height * scale / 2,
                        width: source.width * scale, height: source.height * scale)
                    #expect(!notice.intersects(shown.insetBy(dx: 0.01, dy: 0.01)) && !notice.intersects(frames.foot))
                    #expect(CGRect(origin: .zero, size: size).contains(notice))
                }
            }
        }
    }

    @Test func onlyTheLastFreshMotionSurvivesSlowReceipts() {
        let time = ContinuousClock.now
        let n = PointerQueue.window
        var queue = PointerQueue()
        for x in 1...97 {
            let motion = queue.admit(.init(.move, x: Double(x) / 100), pending: n, at: time)
            #expect(motion == nil)
        }
        let first = queue.release(pending: n - 1, at: time + .milliseconds(30))
        #expect(first == ControlPacket(.move, x: 0.97))
        let extra = queue.release(pending: 0, at: time + .milliseconds(32))
        #expect(extra == nil)
        _ = queue.admit(.init(.scroll, dx: 20, dy: 390), pending: n, at: time)
        _ = queue.admit(.init(.scroll, dx: -12, dy: 995), pending: n, at: time)
        let sum = queue.release(pending: n - 2, at: time + .milliseconds(65))
        #expect(sum == ControlPacket(.scroll, dx: 8, dy: 1200))
        _ = queue.admit(.init(.move, x: 0.97), pending: n, at: time)
        let late = queue.release(pending: 0, at: time + .milliseconds(300))
        #expect(late == nil)
        for kind in [ControlPacket.Kind.click, .drag, .type, .key, .alternateClick] {
            _ = queue.admit(.init(.move), pending: n, at: time)
            let input = queue.admit(.init(kind), pending: n, at: time)
            #expect(input?.kind == kind)
            let stale = queue.release(pending: n - 1, at: time)
            #expect(stale == nil)
        }
    }

    @Test func controlsHaveSymbols() {
        for name in [
            "hand.tap", "hand.draw", "rectangle.and.hand.point.up.left", "dot.scope", "arrow.up.and.down", "command",
            "return", "escape", "arrow.right.to.line", "delete.left", "character.textbox", "doc.on.doc",
            "doc.on.clipboard", "arrow.uturn.backward", "keyboard", "keyboard.chevron.compact.down", "dial.medium",
            "arrow.up.left.and.arrow.down.right", "arrow.down.right.and.arrow.up.left", "rectangle", "iphone.slash",
            "lock.display", "display", "macwindow", "display.trianglebadge.exclamationmark", "qrcode.viewfinder",
        ] {
            #expect(UIImage(systemName: name) != nil, "Missing symbol \(name)")
        }
    }
}
