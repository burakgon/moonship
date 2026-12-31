import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// The simulators and emulators of a computer, on this phone: which one a
/// step of an agent's works with, and where its screen and its buttons stand.
@MainActor struct DevicesTests {
    private static func step(_ id: String, _ line: String, _ more: [String: Any] = [:]) -> [String: Any] {
        ["id": id, "kind": "step", "verb": "run", "turn": "t", "state": "done", "what": line].merging(more) { $1 }
    }
    private func items(_ all: [[String: Any]]) -> [ChatItem] { all.compactMap { ChatItem(json: ["at": 1].merging($0) { $1 }) } }
    private func command(_ line: String, _ more: [String: Any] = [:]) -> DeviceCommand? {
        items([Self.step("a", line, more)]).first.flatMap(DeviceCommand.init)
    }

    @Test func aStepSaysWhichDeviceItWorksWith() {
        let named: [(String, String?)] = [
            ("moonship device tap Continue --on 'iPhone 17'", "iPhone 17"),
            ("moonship device start \"Pixel 9\"", "Pixel 9"),
            ("moonship device rename 'iPhone 17' Tester", "Tester"),
            ("moonship device screen", nil),
            ("xcrun simctl launch booted com.example.app", nil),
            ("cd ios && xcrun simctl install 658C7E8E-E541-4639-B922-69078AEE9B0B build/App.app", "658C7E8E-E541-4639-B922-69078AEE9B0B"),
            ("adb -s emulator-5570 shell input tap 1 2", "emulator-5570"),
            ("~/Library/Android/sdk/platform-tools/adb install app.apk", nil),
            ("emulator -avd Medium_Phone -no-window", "Medium_Phone"),
            ("emulator @Medium_Phone", "Medium_Phone"),
            ("xcodebuild test -scheme App -destination 'platform=iOS Simulator,name=iPhone 17,OS=27.2'", "iPhone 17"),
        ]
        for (line, name) in named {
            let read = command(line)
            #expect(read != nil && read?.name == name, "\(line): \(String(describing: read))")
        }
        for line in [
            "moonship device list", "moonship device kinds", "moonship device delete Old", "xcrun simctl list devices", "adb devices",
            "xcodebuild build -destination 'platform=iOS Simulator,name=iPhone 17'", "xcodebuild test -destination 'platform=macOS'",
            "echo moonship device tap", "cargo test", "grep simctl notes.md",
        ] {
            #expect(command(line) == nil, "\(line)")
        }
        #expect(command("", ["verb": "mcp", "title": "moonship_device_tap"]) == DeviceCommand(items([Self.step("a", "adb shell ls")])[0]))
        #expect(command("", ["verb": "mcp", "title": "moonship_device_list"]) == nil)
        // A number says nothing to a person.
        #expect(command("moonship device tap 1 2 --on avd:Pixel_9")?.called == "Pixel_9")
        #expect(command("adb -s emulator-5570 shell ls")?.called == nil)
    }

    @Test func theDeviceOverAChatIsTheOneWorkedWithLast() {
        let turn: [String: Any] = ["id": "t", "kind": "turn", "began": 1]
        let phone = Self.step("a", "moonship device tap Continue --on 'iPhone 17'")
        let looks = Self.step("b", "moonship device screen"), other = Self.step("c", "adb -s emulator-5570 shell ls")
        #expect(LittleDevice(items([turn, phone, looks]))?.name == "iPhone 17")
        #expect(LittleDevice(items([turn, phone, other]))?.name == "emulator-5570")
        #expect(LittleDevice(items([turn, Self.step("d", "cargo test")])) == nil)
        // Where the browser came after it, that is what is looked at.
        let page = Self.step("e", "moonship browser open localhost:5173", ["out": "4"])
        #expect(LittleDevice(items([turn, phone, page])) == nil)
        #expect(LittleDevice(items([turn, page, phone]))?.name == "iPhone 17")
        // It stays for a while after its turn, and through one that needs none.
        let ended = turn.merging(["end": "done", "at": 1_000_000.0, "ms": 5000]) { $1 }
        let next: [String: Any] = ["id": "t2", "kind": "turn", "began": 2]
        let end = items([ended]).first?.ended.map { Date(timeIntervalSince1970: $0 / 1000) } ?? .distantPast
        #expect(LittleDevice(items([ended, phone]), now: end + 60)?.turn == "t")
        #expect(LittleDevice(items([ended, phone, next]), now: end + 60)?.turn == "t")
        #expect(LittleDevice(items([ended, phone]), now: end + 3600) == nil)
    }

    @Test func aSmallScreenKeepsItsShapeInItsCorner() {
        #expect(Little.size(of: CGSize(width: 884, height: 1920)) == CGSize(width: 72, height: 156))
        #expect(Little.size(of: CGSize(width: 1920, height: 884)) == CGSize(width: 156, height: 72))
        #expect(Little.size(of: CGSize(width: 100, height: 1000)).width == 56)
        #expect(Little.size(of: .zero).height >= 56)
        let tall = Little.size(of: CGSize(width: 884, height: 1920))
        #expect(Little.top(.lowerLeft, tall, high: 600, free: 0) == 600 - 156 - Little.apart)
        #expect(Little.top(.upperRight, tall, high: 600, free: 0) == Little.apart)
        #expect(Little.room(tall) == 156 + Little.apart)
    }

    @Test func theButtonsStandUnderItBesideItOrOnTheOtherHalf() {
        let tall = DeviceFrames(size: CGSize(width: 390, height: 760), division: nil, foot: 80)
        #expect(tall.picture == CGRect(x: 0, y: 0, width: 390, height: 680) && tall.foot.minY == 680)
        let low = DeviceFrames(size: CGSize(width: 760, height: 390), division: nil, foot: 300)
        #expect(low.picture.width == 760 - DeviceFrames.column && low.foot.minX == low.picture.maxX && low.foot.height == 300)
        // Half folded, with the hinge across and along.
        let size = CGSize(width: 700, height: 900)
        let across = DisplayDivision(frame: CGRect(x: 0, y: 440, width: 700, height: 20), in: size, minimum: CGSize(width: 228, height: 170))
        let table = DeviceFrames(size: size, division: across, foot: 80)
        #expect(across != nil && table.picture.maxY <= 440 && table.foot.minY >= 460)
        let along = DisplayDivision(frame: CGRect(x: 340, y: 0, width: 20, height: 900), in: size, minimum: CGSize(width: 228, height: 170))
        let book = DeviceFrames(size: size, division: along, foot: 80)
        #expect(along != nil && book.picture.maxX <= 340 && book.foot.minX >= 360 && book.foot.maxY == 900)
    }

    @Test func aKeyIsToldByItsNumber() {
        #expect(DeviceKey.letter("a") == 4 && DeviceKey.letter("Z") == 29 && DeviceKey.letter("1") == 30 && DeviceKey.letter("0") == 39)
        // By what it says on it: a Turkish keyboard has two.
        #expect(DeviceKey.letter("ı") == 12 && DeviceKey.letter("i") == 12 && DeviceKey.letter("ş") == nil && DeviceKey.letter("") == nil)
        #expect(DeviceKey.held([.command, .shift]) == [0xE1, 0xE3] && DeviceKey.held(.command, command: 0xE0) == [0xE0])
        #expect(DeviceKey.special.contains(DeviceKey.escape) && !DeviceKey.special.contains(44))
    }

    @Test func aPictureIsNamedAsTheSystemNamesItsOwn() throws {
        let told: [String: Any] = ["id": "avd:P", "system": "android", "name": "Pixel 9/a:b", "model": "Pixel 9", "version": "Android 17"]
        let device = try #require(Device(ChatValue(told)))
        let at = Calendar.current.date(from: DateComponents(year: 2026, month: 12, day: 31, hour: 18, minute: 5, second: 9))
        #expect(DevicesModel.name(device, at: try #require(at)) == "Pixel 9 a b 2026-12-31 18.05.09")
        // Its kind is not said twice.
        #expect(device.about == "Android 17" && device.sign == "display")
    }
}
