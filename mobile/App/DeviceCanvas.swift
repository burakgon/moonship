import MoonshipBridge
import MoonshipLink
import SwiftUI
import UIKit

/// The picture of a device in its frame, and every finger on it: each goes to
/// the device as it is, several at once, from beside the picture as well.
struct DeviceCanvas: UIViewRepresentable {
    let model: DevicesModel
    let device: Device
    let renderer: LiveRenderer?
    let screen: DeviceScreen?
    /// How dark it is made: what it shows is not how the device looks now.
    let dim: CGFloat
    /// There is nothing on this phone's screen but its picture.
    let bare: Bool
    let typing: Bool

    func makeUIView(context: Context) -> DevicePad { DevicePad(model) }
    func updateUIView(_ pad: DevicePad, context: Context) { pad.takes(self) }
    static func dismantleUIView(_ pad: DevicePad, coordinator: ()) { pad.leaves() }
}

/// The keys of a keyboard that type nothing, or that a device has to be
/// pressed itself to do what they do there; by their numbers in USB HID, which
/// both systems go by, as UIKit does.
enum DeviceKey {
    static let special = Set([40, 41, 42, 43] + Array(58...69) + Array(73...82))
    static let `return` = 40, escape = 41, delete = 42, tab = 43
    static let right = 79, left = 80, down = 81, up = 82

    /// The keys held with it, from the left hand's.
    static func held(_ flags: UIKeyModifierFlags, command: Int = 0xE3) -> [Int] {
        [(UIKeyModifierFlags.control, 0xE0), (.shift, 0xE1), (.alternate, 0xE2), (.command, command)]
            .filter { flags.contains($0.0) }.map(\.1)
    }

    /// The key of a letter, a figure or a sign that is pressed together with
    /// Command or Control: by what it says on it, wherever that is on this
    /// keyboard.
    static func letter(_ words: String) -> Int? {
        guard let one = words.lowercased().unicodeScalars.first else { return nil }
        switch one {
        case "a"..."z": return 4 + Int(one.value - 97)
        case "1"..."9": return 30 + Int(one.value - 49)
        case "0": return 39
        case "ı": return 12
        default:
            let signs: [Unicode.Scalar: Int] = [
                " ": 44, "-": 45, "=": 46, "+": 46, "[": 47, "]": 48, "\\": 49, ";": 51, "'": 52, "`": 53, ",": 54,
                ".": 55, "/": 56,
            ]
            return signs[one]
        }
    }
}

final class DevicePad: UIView, UIKeyInput {
    private struct Picture {
        let renderer: LiveRenderer
        let screen: DeviceScreen
    }

    private let model: DevicesModel
    /// The device's rim, and in it the glass.
    private let rim = UIView()
    private let glass = UIView()
    private let shade = UIView()
    /// What comes up for the keys of a keyboard that is connected: nothing.
    private let nothing = UIView()
    private var value: DeviceCanvas?
    private var shown: Picture?
    /// It takes the place of `shown` once it is on the glass.
    private var coming: Picture?

    private var fingers = [UITouch: Int]()
    /// The keys of a keyboard that are held on the device now.
    private var held = [UIKeyboardHIDUsage: [Int]]()
    /// Where this phone's keyboard begins, in this view; none where one is
    /// connected.
    private var board: CGFloat?
    /// Where it was touched last, in parts of its height.
    private var touched: CGFloat = 1

    /// How far beside the picture a finger is still meant for the device: one
    /// that comes in over its edge does what it does on a real one.
    private static let beside: CGFloat = 36
    /// What stands on the keyboard: see `DeviceKeys`.
    static let keys: CGFloat = 52

    // It types what it is given, and nothing of its own.
    var autocorrectionType = UITextAutocorrectionType.no
    var autocapitalizationType = UITextAutocapitalizationType.none
    var spellCheckingType = UITextSpellCheckingType.no
    var smartQuotesType = UITextSmartQuotesType.no
    var smartDashesType = UITextSmartDashesType.no
    var smartInsertDeleteType = UITextSmartInsertDeleteType.no
    var inlinePredictionType = UITextInlinePredictionType.no
    var keyboardAppearance = UIKeyboardAppearance.dark

    init(_ model: DevicesModel) {
        self.model = model
        super.init(frame: .zero)
        isMultipleTouchEnabled = true
        // Over a keyboard its upper end goes out of sight, not over the names.
        clipsToBounds = true
        rim.isUserInteractionEnabled = false
        rim.backgroundColor = UIColor(white: 0.1, alpha: 1)
        rim.layer.borderColor = UIColor(white: 0.34, alpha: 1).cgColor
        rim.layer.cornerCurve = .continuous
        glass.backgroundColor = .black
        glass.clipsToBounds = true
        glass.layer.cornerCurve = .continuous
        shade.backgroundColor = .black
        shade.alpha = 0
        addSubview(rim)
        rim.addSubview(glass)
        glass.addSubview(shade)
        // Two fingers of a trackpad, or a wheel, move what is under them.
        let wheel = UIPanGestureRecognizer(target: self, action: #selector(wheels))
        wheel.allowedScrollTypesMask = .all
        wheel.allowedTouchTypes = []
        wheel.cancelsTouchesInView = false
        addGestureRecognizer(wheel)
        NotificationCenter.default.addObserver(
            self, selector: #selector(keyboardMoves), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
        isAccessibilityElement = true
        accessibilityIdentifier = "device-canvas"
        accessibilityTraits = [.image, .allowsDirectInteraction]
        inputAssistantItem.leadingBarButtonGroups = []
        inputAssistantItem.trailingBarButtonGroups = []
    }
    required init?(coder: NSCoder) { fatalError() }

    func takes(_ value: DeviceCanvas) {
        let before = self.value
        self.value = value
        if before?.device.id != value.device.id {
            letGo()
            touched = 1
            accessibilityLabel = String(localized: "Screen of \(value.device.name)")
        }
        accessibilityValue = value.dim > 0 ? nil : value.device.version
        change(to: value.renderer, of: value.screen)
        if before?.dim != value.dim {
            UIView.animate(withDuration: before == nil ? 0 : 0.2) { self.shade.alpha = value.dim }
        }
        if before?.typing != value.typing {
            // Not in the middle of what SwiftUI is laying out.
            Task {
                if isFirstResponder { reloadInputViews() } else if value.typing { becomeFirstResponder() }
                UIView.animate(withDuration: 0.25) { self.lifts() }
            }
        }
        setNeedsLayout()
    }

    /// The page is gone.
    func leaves() {
        letGo()
        for picture in [shown, coming] { picture?.renderer.clear() }
        (shown, coming) = (nil, nil)
    }

    // MARK: The picture

    private func change(to renderer: LiveRenderer?, of screen: DeviceScreen?) {
        guard let renderer, let screen else {
            leavesPicture()
            return
        }
        guard renderer !== shown?.renderer, renderer !== coming?.renderer else { return }
        coming?.renderer.clear()
        coming = Picture(renderer: renderer, screen: screen)
        let before = renderer.onPresented
        renderer.onPresented = { [weak self, weak renderer] in
            before?()
            guard let self, let renderer, coming?.renderer === renderer else { return }
            comes()
        }
        // Out of sight until there is something on it: a device that turns
        // stays as it was for so long.
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        renderer.layer.opacity = 0
        glass.layer.insertSublayer(renderer.layer, below: shade.layer)
        renderer.resize(CGRect(origin: .zero, size: fitted(screen.size)))
        CATransaction.commit()
    }

    private func comes() {
        shown?.renderer.clear()
        (shown, coming) = (coming, nil)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        shown?.renderer.layer.opacity = 1
        place()
        CATransaction.commit()
    }

    private func leavesPicture() {
        guard shown != nil || coming != nil else { return }
        for picture in [shown, coming] { picture?.renderer.clear() }
        (shown, coming) = (nil, nil)
        setNeedsLayout()
    }

    private var edge: CGFloat { value?.bare == true ? 0 : max(4, min(9, min(bounds.width, bounds.height) * 0.014)) }

    /// What there is for the picture: its frame goes round it, and does not
    /// touch the sides.
    private var room: CGSize {
        CGSize(width: bounds.width - 2 * (edge > 0 ? edge + 6 : 0), height: bounds.height - 2 * edge)
    }

    /// How large a picture of this shape is in the room here, on whole pixels.
    private func fitted(_ size: CGSize) -> CGSize {
        let scale = max(1, traitCollection.displayScale)
        let room = room
        guard size.width > 0, size.height > 0, room.width > 0, room.height > 0 else { return .zero }
        let by = min(room.width / size.width, room.height / size.height)
        return CGSize(
            width: (size.width * by * scale).rounded(.down) / scale,
            height: (size.height * by * scale).rounded(.down) / scale)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        place()
        if let coming { coming.renderer.resize(CGRect(origin: .zero, size: fitted(coming.screen.size))) }
        CATransaction.commit()
        let scale = max(1, traitCollection.displayScale)
        model.fills(CGSize(width: room.width * scale, height: room.height * scale))
    }

    private func place() {
        let known = value?.device.size ?? .zero
        let shape = shown?.screen.size ?? (known.width > 0 && known.height > 0 ? known : CGSize(width: 9, height: 19.5))
        let size = fitted(shape)
        let scale = max(1, traitCollection.displayScale)
        func pixel(_ at: CGFloat) -> CGFloat { (at * scale).rounded() / scale }
        rim.transform = .identity
        rim.frame = CGRect(
            x: pixel((bounds.width - size.width) / 2) - edge, y: pixel((bounds.height - size.height) / 2) - edge,
            width: size.width + 2 * edge, height: size.height + 2 * edge)
        glass.frame = CGRect(x: edge, y: edge, width: size.width, height: size.height)
        shade.frame = glass.bounds
        shown?.renderer.resize(glass.bounds)
        // As round as it is itself; until that is known, about as most are.
        let corners = shown.map { picture in
            picture.screen.corners.map { $0 * size.width / max(1, picture.screen.size.width) }
        } ?? Array(repeating: min(size.width, size.height) * 0.1, count: 4)
        let most = corners.max() ?? 0
        let all: [CACornerMask] = [.layerMinXMinYCorner, .layerMaxXMinYCorner, .layerMaxXMaxYCorner, .layerMinXMaxYCorner]
        let round = CACornerMask(zip(all, corners).filter { $0.1 > most / 2 }.map(\.0))
        (glass.layer.cornerRadius, glass.layer.maskedCorners) = (most, round)
        (rim.layer.cornerRadius, rim.layer.maskedCorners) = (most > 0 ? most + edge : 3, most > 0 ? round : CACornerMask(all))
        rim.layer.borderWidth = edge > 0 ? 1 / scale : 0
        rim.transform = CGAffineTransform(translationX: 0, y: -lift)
    }

    // MARK: Over a keyboard

    /// How much of this view a keyboard covers, with what stands on it.
    private var covered: CGFloat {
        guard value?.typing == true, let window else { return 0 }
        let foot = convert(CGPoint(x: 0, y: window.bounds.maxY - window.safeAreaInsets.bottom), from: window).y
        return max(0, bounds.maxY - min(board ?? foot, foot) + Self.keys)
    }

    /// How far the picture goes up over a keyboard: so far that the place that
    /// was touched last is seen, with a line of text under it.
    private var lift: CGFloat {
        let covered = covered
        guard covered > 0 else { return 0 }
        let free = bounds.height - covered
        let most = max(0, rim.center.y + rim.bounds.height / 2 - free + Measure.gap)
        let place = rim.center.y - rim.bounds.height / 2 + glass.frame.minY + glass.bounds.height * touched
        return min(most, max(0, place + 72 - free))
    }

    @objc private func keyboardMoves(_ note: Notification) {
        guard let window, let frame = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
        let here = convert(window.convert(frame, from: window.screen.coordinateSpace), from: window)
        // One that is connected shows none here, or a bar of suggestions.
        let up = isFirstResponder && frame.height > 120 && here.minY < window.bounds.maxY - 1
        board = up ? here.minY : nil
        let time = note.userInfo?[UIResponder.keyboardAnimationDurationUserInfoKey] as? Double ?? 0.25
        let curve = note.userInfo?[UIResponder.keyboardAnimationCurveUserInfoKey] as? UInt ?? 7
        UIView.animate(
            withDuration: time, delay: 0, options: [UIView.AnimationOptions(rawValue: curve << 16), .beginFromCurrentState]
        ) { self.lifts() }
    }

    private func lifts() { rim.transform = CGAffineTransform(translationX: 0, y: -lift) }

    // MARK: Fingers

    private func part(_ touch: UITouch) -> CGPoint {
        let place = touch.location(in: glass)
        return CGPoint(
            x: min(1, max(0, place.x / max(1, glass.bounds.width))),
            y: min(1, max(0, place.y / max(1, glass.bounds.height))))
    }

    private func tell(_ touches: Set<UITouch>, _ phase: DeviceTouch.Phase, _ event: UIEvent?) {
        let told = touches.compactMap { touch -> DeviceTouch? in
            guard let finger = fingers[touch] else { return nil }
            let place = part(touch)
            return DeviceTouch(finger, phase, x: place.x, y: place.y)
        }
        if !told.isEmpty { model.touch(told, at: event?.timestamp ?? ProcessInfo.processInfo.systemUptime) }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        // One that can only be looked at says so by itself.
        guard value?.dim == 0, value?.device.deaf == nil, !glass.bounds.isEmpty else { return }
        let reach = glass.bounds.insetBy(dx: -Self.beside, dy: -Self.beside)
        for touch in touches where reach.contains(touch.location(in: glass)) {
            // The last of ten is the wheel's.
            fingers[touch] = (0..<9).first { !fingers.values.contains($0) }
        }
        tell(touches, .down, event)
        // The keys of a keyboard that is connected go to what is touched.
        if !isFirstResponder { becomeFirstResponder() }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) { tell(touches, .moved, event) }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) { ends(touches, event) }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { ends(touches, event) }

    private func ends(_ touches: Set<UITouch>, _ event: UIEvent?) {
        tell(touches, .up, event)
        if let last = touches.first(where: { fingers[$0] != nil }) { touched = part(last).y }
        for touch in touches { fingers[touch] = nil }
        if fingers.isEmpty, value?.typing == true { UIView.animate(withDuration: 0.25) { self.lifts() } }
    }

    /// Nothing is held on a device that is no longer in front.
    private func letGo() {
        if !fingers.isEmpty {
            model.touch(
                fingers.map { DeviceTouch($0.value, .up, x: part($0.key).x, y: part($0.key).y) },
                at: ProcessInfo.processInfo.systemUptime)
            fingers = [:]
        }
        for keys in held.values { for key in keys.reversed() { model.key(key, down: false) } }
        held = [:]
    }

    @objc private func wheels(_ pan: UIPanGestureRecognizer) {
        guard value?.dim == 0, !glass.bounds.isEmpty else { return }
        let by = pan.translation(in: glass)
        pan.setTranslation(.zero, in: glass)
        let place = pan.location(in: glass)
        let ends = pan.state == .ended || pan.state == .cancelled || pan.state == .failed
        guard ends || by != .zero else { return }
        model.scroll(
            at: CGPoint(
                x: min(1, max(0, place.x / glass.bounds.width)), y: min(1, max(0, place.y / glass.bounds.height))),
            by: CGVector(dx: by.x / glass.bounds.width, dy: by.y / glass.bounds.height), ends: ends)
    }

    // MARK: Keys

    override var canBecomeFirstResponder: Bool { true }
    /// This phone's own keys come up only where they are asked for.
    override var inputView: UIView? { value?.typing == true ? nil : nothing }
    var hasText: Bool { true }

    @discardableResult override func resignFirstResponder() -> Bool {
        let leaves = super.resignFirstResponder()
        if leaves {
            letGo()
            // Put away by the system's own key, or as another field is written in.
            if value?.typing == true { model.typing = false }
        }
        return leaves
    }

    func insertText(_ text: String) {
        switch text {
        case "\n", "\r": model.strike(DeviceKey.return)
        case "\t": model.strike(DeviceKey.tab)
        default: model.type(text)
        }
    }

    func deleteBackward() { model.strike(DeviceKey.delete) }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        action == #selector(paste(_:)) ? UIPasteboard.general.hasStrings : super.canPerformAction(action, withSender: sender)
    }

    override func paste(_ sender: Any?) { if let text = UIPasteboard.general.string { model.paste(text) } }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let rest = presses.filter { !($0.key.map(press) ?? false) }
        if !rest.isEmpty { super.pressesBegan(rest, with: event) }
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        lift(presses)
        super.pressesEnded(presses, with: event)
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        lift(presses)
        super.pressesCancelled(presses, with: event)
    }

    /// Whether the key went to the device as a key. What types a letter comes
    /// back as that letter: it may stand elsewhere on the device's keyboard.
    private func press(_ key: UIKey) -> Bool {
        let flags = key.modifierFlags
        let code = key.keyCode == .keypadEnter ? DeviceKey.return : key.keyCode.rawValue
        if DeviceKey.special.contains(code) {
            let with = DeviceKey.held(flags)
            for one in with + [code] { model.key(one, down: true) }
            held[key.keyCode] = with + [code]
            return true
        }
        guard !flags.isDisjoint(with: [.command, .control]) else { return false }
        let words = key.charactersIgnoringModifiers.lowercased()
        if flags.contains(.command), words == "v" {
            paste(nil)
            return true
        }
        guard let code = DeviceKey.letter(words) else { return false }
        model.strike(code, with: DeviceKey.held(flags, command: model.command))
        if flags.contains(.command), words == "c" || words == "x" { model.takeCopied() }
        return true
    }

    private func lift(_ presses: Set<UIPress>) {
        for key in presses.compactMap(\.key) {
            for one in (held.removeValue(forKey: key.keyCode) ?? []).reversed() { model.key(one, down: false) }
        }
    }
}
