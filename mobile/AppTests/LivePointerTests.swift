import Foundation
import MoonshipLink
import Testing
import UIKit

@testable import Moonship

@MainActor struct LivePointerTests {
    @Test func accessibilityFollowsTheImageAcrossZoomScrollAndRotation() throws {
        let view = ZoomPicture.ZoomView()
        let picture = CGSize(width: 720, height: 1248)
        view.photo.image = UIGraphicsImageRenderer(size: picture).image { _ in }
        view.frame = CGRect(x: 20, y: 40, width: 860, height: 520)
        view.layoutIfNeeded()
        func verify(_ region: CGRect) {
            let expected = UIAccessibility.convertToScreenCoordinates(region, in: view)
            let actual = view.accessibilityFrame
            #expect(abs(actual.minX - expected.minX) < 1)
            #expect(abs(actual.minY - expected.minY) < 1)
            #expect(abs(actual.width - expected.width) < 1)
            #expect(abs(actual.height - expected.height) < 1)
        }
        verify(CGRect(x: 280, y: 0, width: 300, height: 520))
        view.setZoomScale(view.minimumZoomScale * 2, animated: false)
        view.contentOffset = .init(x: 0, y: 240)
        view.layoutIfNeeded()
        verify(CGRect(x: 130, y: 240, width: 600, height: 520))
        view.setZoomScale(view.minimumZoomScale, animated: false)
        view.frame.size = .init(width: 300, height: 700)
        view.layoutIfNeeded()
        verify(CGRect(x: 0, y: 90, width: 300, height: 520))
        // The live viewport centers through insets instead of moving its content.
        let live = UIScrollView(frame: .init(x: 0, y: 0, width: 860, height: 520))
        let surface = UIView(frame: .init(x: 0, y: 0, width: 300, height: 520))
        live.addSubview(surface)
        live.contentInset = .init(top: 0, left: 280, bottom: 0, right: 280)
        live.contentOffset = .init(x: -280, y: 0)
        let frame = try #require(live.previewAccessibilityFrame(of: surface))
        #expect(frame == UIAccessibility.convertToScreenCoordinates(surface.bounds, in: surface))
    }

    @Test func zoomedStillKeepsTheSameContentAtTheCenterWithOrWithoutTools() {
        let view = ZoomPicture.ZoomView()
        view.photo.image = UIGraphicsImageRenderer(size: .init(width: 750, height: 1000)).image { _ in }
        view.frame = CGRect(x: 0, y: 0, width: 375, height: 560)
        view.layoutIfNeeded()
        #expect(view.zoomScale == view.minimumZoomScale)
        view.setZoomScale(view.minimumZoomScale * 2.5, animated: false)
        view.contentOffset = CGPoint(x: 160, y: 240)
        view.layoutIfNeeded()
        func center() -> CGPoint {
            view.photo.convert(CGPoint(x: view.bounds.midX, y: view.bounds.midY), from: view)
        }
        let target = center()
        for size in [CGSize(width: 375, height: 644), CGSize(width: 495, height: 644), CGSize(width: 375, height: 560)]
        {
            view.frame.size = size
            view.layoutIfNeeded()
            #expect(abs(view.zoomScale / view.minimumZoomScale - 2.5) < 0.01)
            #expect(abs(center().x - target.x) < 1 && abs(center().y - target.y) < 1)
        }
        view.setZoomScale(view.minimumZoomScale, animated: false)
        view.frame.size = .init(width: 644, height: 355)
        view.layoutIfNeeded()
        #expect(view.zoomScale == view.minimumZoomScale)
    }

    @Test func unansweredCommandsAreNeverReportedAsViewOnly() {
        typealias Notice = LivePlayback.ControlNotice
        for videoEnded in [true, false] {
            #expect(Notice.interruption(unanswered: true, streamClosed: videoEnded) == .unconfirmed)
        }
        #expect(Notice.interruption(unanswered: false, streamClosed: true) == .stopped)
        #expect(Notice.interruption(unanswered: false, streamClosed: false) == .window)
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

    @Test func liveTextUsesTheSpaceNextToTheVideoOnWideScreens() throws {
        let wide = CGSize(width: 624, height: 176)
        let phone = CGSize(width: 375, height: 290)
        let fold = try #require(
            DisplayDivision(
                frame: CGRect(x: 301, y: 0, width: 8, height: 176), in: wide, minimum: CGSize(width: 228, height: 100)))
        for preference in [nil, false, true] as [Bool?] {
            for division in [nil, fold] {
                let frames = LiveDeckLayout(
                    size: wide, division: division, enabled: true, preference: preference, typing: true)
                let controls = try #require(frames.input)
                #expect(controls.width >= 264 && controls.height == wide.height)
                #expect(!controls.intersects(frames.picture) && frames.picture.height == wide.height)
                #expect(frames.pad == nil)
                if division != nil { #expect(frames.picture.maxX <= 301 && controls.minX >= 309) }
            }
            let small = LiveDeckLayout(size: phone, division: nil, enabled: true, preference: preference, typing: true)
            #expect(small.pad == nil && small.input == nil && small.picture.size == phone)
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

    @Test func viewingWithoutControlKeepsThePictureOnOneSideOfTheHinge() throws {
        let size = CGSize(width: 960, height: 680)
        for gap in [CGRect(x: 467, y: 0, width: 2, height: 680), CGRect(x: 0, y: 302, width: 960, height: 3)] {
            let fold = try #require(DisplayDivision(frame: gap, in: size, minimum: CGSize(width: 228, height: 170)))
            for choice: Bool? in [nil, false, true] {
                let view = LiveDeckLayout(size: size, division: fold, enabled: false, preference: choice)
                #expect(!view.picture.intersects(gap))
                #expect(view.pad == nil && view.input == nil)
                let inspector = try #require(view.inspector)
                #expect(!inspector.intersects(gap) && !inspector.intersects(view.picture))
                let flat = LiveDeckLayout(size: size, division: nil, enabled: false, preference: choice)
                #expect(flat.picture == CGRect(origin: .zero, size: size) && flat.inspector == nil)
            }
        }
    }

    @Test func theTrackpadAndPictureNeverStraddleAnActiveHinge() throws {
        let size = CGSize(width: 960, height: 680)
        for gap in [CGRect(x: 467, y: 0, width: 2, height: 680), CGRect(x: 0, y: 302, width: 960, height: 3)] {
            let fold = try #require(DisplayDivision(frame: gap, in: size, minimum: CGSize(width: 228, height: 170)))
            let frames = LiveDeckLayout(size: size, division: fold, enabled: true, preference: nil)
            let pad = try #require(frames.pad)
            #expect(!pad.intersects(gap) && !frames.picture.intersects(gap) && !pad.intersects(frames.picture))
            #expect(CGRect(origin: .zero, size: size).contains(pad))
            #expect(LiveDeckLayout(size: size, division: fold, enabled: false, preference: true).pad == nil)
            #expect(LiveDeckLayout(size: size, division: fold, enabled: true, preference: false).pad == nil)
        }
        for size in [CGSize(width: 466, height: 600), CGSize(width: 680, height: 397), CGSize(width: 320, height: 420)]
        {
            #expect(LiveDeckLayout(size: size, division: nil, enabled: true, preference: nil).pad == nil)
            let chosen = LiveDeckLayout(size: size, division: nil, enabled: true, preference: true)
            let pad = try #require(chosen.pad)
            #expect(pad.height >= 150 && chosen.picture.height >= 160)
            #expect(CGRect(origin: .zero, size: size).contains(pad))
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
        for name in ["hand.tap", "rectangle.and.hand.point.up.left", "cursorarrow.click.2", "dot.scope"] {
            #expect(UIImage(systemName: name) != nil, "Missing symbol \(name)")
        }
    }
}
