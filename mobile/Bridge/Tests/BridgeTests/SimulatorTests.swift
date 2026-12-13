import CoreGraphics
import Foundation
import Testing

@testable import MoonshipBridge

@Test func simulatorGesturesStayBoundedAndSelectOnlyKnownCommands() throws {
    let gesture = SimulatorAction.touch(.zero, .init(x: 1, y: 1), seconds: 18)
    #expect(try gesture.appleInput(hasHinge: true) == "drag 0.0 0.0 1.0 1.0 2.5")
    #expect(try gesture.androidInput(width: 1080, height: 2400) == "shell input swipe 0 0 1079 2399 2500")
    let tap = SimulatorAction.touch(.zero, .zero, seconds: 0)
    #expect(try tap.androidInput(width: 10, height: 5) == "shell input tap 0 0")
    let book = SimulatorAction.posture(.book)
    #expect(try book.appleInput(hasHinge: true) == "hinge 122 0.6")
    #expect(throws: BridgeFailure.malformed) { try book.appleInput(hasHinge: false) }
    #expect(throws: BridgeFailure.malformed) { try book.androidInput(width: 1, height: 1) }
    let invalid: [SimulatorAction] = [
        .touch(.zero, .zero, seconds: .nan), .touch(.zero, .init(x: CGFloat.infinity, y: 0), seconds: 0.5),
        .touch(.init(x: -0.1, y: 0), .zero, seconds: 0.4), .pinch(.init(x: 0.5, y: 0.5), factor: .infinity),
    ]
    for action in invalid {
        #expect(throws: BridgeFailure.malformed) { try action.appleInput(hasHinge: false) }
        #expect(throws: BridgeFailure.malformed) { try action.androidInput(width: 400, height: 800) }
    }
}

@Test func androidDiscoveryExcludesPhysicalNetworkOfflineAndAmbiguousTargets() throws {
    let devices = AndroidEmulator.parse(
        Data(
            """
            List of devices attached
            MB123456789 device model:Phone transport_id:4
            192.0.2.1:5555 device model:Tablet transport_id:2
            emulator-5554 offline transport_id:8
            emulator-5556 device model:Pixel transport_id:7
            emulator-5556 device model:Pixel transport_id:9
            emulator-5558 unauthorized transport_id:3
            emulator-5560 device model:Pixel
            emulator-5700;echo device transport_id:1
            emulator-6100 device transport_id:1.0
            """.utf8))
    #expect(devices.count == 1)
    let device = try #require(devices.first)
    #expect(device.id == "emulator-5556" && device.transport == 7 && device.model == "Pixel")
    let state = Data("9967E908-B7C5-46CE-A74A-CF17262816A2:1\n".utf8)
    let png = Data([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 4, 0, 0, 0, 2, 0])
    let capture = try AndroidEmulator.Frame(serial: device.id, bytes: state + png)
    let action = SimulatorAction.touch(.zero, .init(x: 0.5, y: 0.25), seconds: 0.3)
    let command = try device.command(action, frame: capture)
    #expect(command.contains("input swipe 0 0 512 128 300"))
    #expect(command.contains("ro.kernel.qemu") && command.contains("adb -t 7"))
    let other = try AndroidEmulator.Frame(serial: "emulator-5564", bytes: state + png)
    #expect(!capture.sameDisplay(as: other))
    #expect(throws: BridgeFailure.malformed) { try device.command(action, frame: other) }
    for broken in [png, state, Data("no\n".utf8) + png, state + png.prefix(18)] {
        #expect(throws: BridgeFailure.malformed) { try AndroidEmulator.Frame(serial: device.id, bytes: broken) }
    }
}
