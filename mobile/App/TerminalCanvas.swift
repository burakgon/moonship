import MoonshipBridge
import MoonshipLink
import SwiftUI
import UIKit

struct TerminalCanvas: UIViewRepresentable {
    let terminal: Terminal
    let active: Bool
    let type: TypeSettings
    let openURL: (URL) -> Void
    let activate: () -> Void
    let overview: () -> Void
    let paste: (String) -> Void
    @Environment(\.theme) private var theme
    @Environment(TerminalZoom.self) private var zoom
    @Environment(Fleet.self) private var fleet
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeUIView(context: Context) -> GridView { GridView() }

    func updateUIView(_ view: GridView, context: Context) {
        view.configure(terminal: terminal, active: active, theme: theme, type: type)
        view.openURL = openURL
        view.activate = activate
        view.zoom = zoom
        view.fleet = fleet
        view.reduceMotion = reduceMotion
        view.overview = overview
        view.input.pasteText = paste
        view.input.holdsFocus = active && terminal.keepsControls
        view.input.enabledForInput = active && terminal.canType
        view.setKeyboard(active && terminal.keyboard && terminal.keepsControls && !terminal.isFinding)
    }

    static func dismantleUIView(_ view: GridView, coordinator: ()) { view.releaseInput() }
}

/// A real text input view gives iOS control of marked text, dictation and
/// autocorrection boundaries. Only committed graphemes reach the Terminal.
final class TerminalInput: UITextView, UITextViewDelegate {
    weak var terminal: Terminal?
    var pasteText: ((String) -> Void)?
    var holdsFocus = false
    var enabledForInput = false {
        didSet {
            if enabledForInput != oldValue { resetBuffer() }
        }
    }
    private var sending = false
    private enum DeletePress {
        case idle, software, hardware, awaitingRelease
    }
    private var deletion = DeletePress.idle

    /// A held key belongs to the terminal where the press began. UIKit
    /// delivers a key-up for hardware. A software hold has no such event,
    /// so break the editing session to cancel it before reusing this view.
    func endInput() {
        switch deletion {
        case .hardware: deletion = .awaitingRelease
        case .software:
            deletion = .idle
            if isFirstResponder { resignFirstResponder() }
        case .idle, .awaitingRelease: break
        }
    }

    init() {
        super.init(frame: .zero, textContainer: nil)
        isScrollEnabled = false
        textContainerInset = .zero
        textContainer.lineFragmentPadding = 0
        backgroundColor = .clear
        textColor = .clear
        tintColor = .clear
        autocorrectionType = .no
        autocapitalizationType = .none
        spellCheckingType = .no
        smartQuotesType = .no
        smartDashesType = .no
        smartInsertDeleteType = .no
        inlinePredictionType = .no
        keyboardType = .default
        returnKeyType = .default
        textContentType = nil
        inputAssistantItem.leadingBarButtonGroups = []
        inputAssistantItem.trailingBarButtonGroups = []
        isAccessibilityElement = false
        delegate = self
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }
    override var canBecomeFirstResponder: Bool { holdsFocus }

    override func becomeFirstResponder() -> Bool {
        guard holdsFocus, let terminal else { return false }
        // UIKit can end editing in the old canvas synchronously. Transfer
        // first so its delegate cannot clear the new canvas's keyboard.
        let previous = terminal.inputOwner
        terminal.inputOwner = self
        if super.becomeFirstResponder() { return true }
        if terminal.inputOwner === self { terminal.inputOwner = previous }
        return false
    }
    // Handle taps with the terminal recognizers, including while composing.
    override func point(inside point: CGPoint, with event: UIEvent?) -> Bool { false }

    // UIKit stops repeating Delete at the beginning of a document. The
    // editable line lives in the PTY. Keep a single invisible boundary
    // behind the caret, never the text the user just sent.
    private static let boundary = "\u{200B}"

    private func resetBuffer() {
        guard !sending else { return }
        sending = true
        text = enabledForInput ? Self.boundary : ""
        selectedRange = NSRange(location: textStorage.length, length: 0)
        textColor = .clear
        backgroundColor = .clear
        sending = false
    }

    override func deleteBackward() {
        guard deletion != .awaitingRelease else { return }
        if deletion == .idle { deletion = .software }
        if markedTextRange != nil || (textStorage.length > 0 && text != Self.boundary) {
            super.deleteBackward()
        } else if enabledForInput && terminal?.canType == true {
            terminal?.key(4)
        } else {
            terminal?.rejectInput()
        }
    }

    // After a prolonged hold iOS switches to deleting ranges. A range
    // containing just our boundary still represents one terminal key.
    func textView(_ view: UITextView, shouldChangeTextInRanges ranges: [NSValue], replacementText text: String) -> Bool
    {
        if !sending, text.isEmpty, markedTextRange == nil, self.text == Self.boundary,
            ranges.contains(where: { $0.rangeValue == NSRange(location: 0, length: 1) })
        {
            deleteBackward()
            return false
        }
        return true
    }

    func textViewDidChange(_ view: UITextView) { commit() }

    override func unmarkText() {
        super.unmarkText()
        commit()
    }

    private func commit() {
        guard !sending else { return }
        if markedTextRange != nil {
            backgroundColor = .secondarySystemBackground
            textColor = .label
            return
        }
        var value = text ?? ""
        if value.hasPrefix(Self.boundary) { value.removeFirst() }
        resetBuffer()
        guard !value.isEmpty else { return }
        if deletion == .software { deletion = .idle }
        if enabledForInput, terminal?.canType == true { terminal?.type(value) } else { terminal?.rejectInput() }
    }

    func textViewDidEndEditing(_ textView: UITextView) {
        guard let terminal, terminal.inputOwner === self else { return }
        // A split view can end editing just before detaching its cover
        // canvas. Let willMove(toWindow:) or a new owner finish that
        // handoff before interpreting this as a keyboard dismissal.
        DispatchQueue.main.async { [weak self, weak terminal] in
            guard let self, let terminal, terminal.inputOwner === self, !self.isFirstResponder else { return }
            terminal.inputOwner = nil
            if terminal.keyboard { terminal.keyboard = false }
        }
    }

    override func paste(_ sender: Any?) {
        guard enabledForInput, terminal?.canType == true else {
            terminal?.rejectInput()
            return
        }
        if let value = UIPasteboard.general.string { pasteText?(value) }
    }

    override func copy(_ sender: Any?) {
        guard let terminal, let (a, b) = terminal.selection, let value = terminal.visible?.copy(a, b) else { return }
        UIPasteboard.general.string = value
        terminal.selection = nil
    }

    private func endDelete(_ presses: Set<UIPress>) {
        if presses.contains(where: { $0.key?.keyCode == .keyboardDeleteOrBackspace }) {
            deletion = .idle
        }
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        endDelete(presses)
        super.pressesCancelled(presses, with: event)
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        endDelete(presses)
        super.pressesEnded(presses, with: event)
    }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        if presses.contains(where: { $0.key?.keyCode == .keyboardDeleteOrBackspace }) {
            deletion = .hardware
        }
        guard enabledForInput, terminal?.canType == true else {
            // Keep window shortcuts such as ⌘1 available while Open is
            // pending. Consuming Command here also swallows the chord.
            if terminal?.pendingOpen != nil {
                let shortcuts = presses.filter { press in
                    guard let key = press.key else { return false }
                    return key.modifierFlags.contains(.command) || key.keyCode == .keyboardLeftGUI
                        || key.keyCode == .keyboardRightGUI
                }
                if !shortcuts.isEmpty { super.pressesBegan(shortcuts, with: event) }
                if shortcuts.count == presses.count { return }
            }
            terminal?.rejectInput()
            return
        }
        guard markedTextRange == nil, let terminal else {
            super.pressesBegan(presses, with: event)
            return
        }
        var remaining = Set<UIPress>()
        for press in presses {
            guard let key = press.key else {
                remaining.insert(press)
                continue
            }
            let flags = key.modifierFlags
            if flags.contains(.command) {
                switch key.charactersIgnoringModifiers.lowercased() {
                case "v": paste(nil)
                case "c" where terminal.selection != nil: copy(nil)
                case "a": terminal.selectVisibleText()
                default: remaining.insert(press)
                }
                continue
            }
            let modifiers: UInt8 =
                (flags.contains(.shift) ? 1 : 0) | (flags.contains(.alternate) ? 2 : 0)
                | (flags.contains(.control) ? 4 : 0)
            let code: UInt16? =
                switch key.keyCode {
                case .keyboardEscape: 1
                case .keyboardReturnOrEnter, .keypadEnter: 2
                case .keyboardTab: 3
                case .keyboardDeleteOrBackspace: modifiers == 0 ? nil : 4
                case .keyboardInsert: 5
                case .keyboardDeleteForward: 6
                case .keyboardLeftArrow: 7
                case .keyboardRightArrow: 8
                case .keyboardUpArrow: 9
                case .keyboardDownArrow: 10
                case .keyboardPageUp: 11
                case .keyboardPageDown: 12
                case .keyboardHome: 13
                case .keyboardEnd: 14
                default: nil
                }
            if let code {
                terminal.key(code, extra: modifiers)
            } else if (58...69).contains(key.keyCode.rawValue) {
                terminal.key(UInt16(key.keyCode.rawValue - 37), extra: modifiers)
            } else if modifiers & 6 != 0, !key.charactersIgnoringModifiers.isEmpty {
                terminal.key(0, text: key.charactersIgnoringModifiers, extra: modifiers)
            } else {
                remaining.insert(press)
            }
        }
        if !remaining.isEmpty { super.pressesBegan(remaining, with: event) }
    }
}

extension Screen {
    func routesPanToProgram(_ facts: Facts, direct: Bool) -> Bool {
        guard tracksMouse else { return false }
        guard direct, !alternate else { return true }
        // An inline Antigravity prompt can request mouse clicks while its
        // transcript still lives in the terminal's normal scrollback.
        let agent = facts.app.isEmpty ? facts.program.split(separator: "/").last?.lowercased() : facts.app.lowercased()
        return agent != "antigravity" && agent != "agy"
    }
}

/// UIKit resets translation at the recognition threshold. Keep the
/// original contact so a drag out and back ends on the original row.
private final class GridPan: UIPanGestureRecognizer {
    var sendsWheel = false
    private(set) var contact: CGPoint?
    private var vertical = VerticalRelease()
    private(set) var rested = false

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        if numberOfTouches == 0, touches.count == 1, let touch = touches.first, touch.type == .direct {
            let start = touch.location(in: view)
            contact = start
            vertical.sample(y: start.y, at: touch.timestamp)
        }
        super.touchesBegan(touches, with: event)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        if contact != nil, let touch = touches.first {
            vertical.sample(y: touch.location(in: view).y, at: touch.timestamp)
        }
        super.touchesMoved(touches, with: event)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        if contact != nil, let touch = touches.first {
            rested = vertical.held(y: touch.location(in: view).y, at: touch.timestamp)
        }
        super.touchesEnded(touches, with: event)
    }

    override func reset() {
        super.reset()
        vertical = VerticalRelease()
        rested = false
        contact = nil
    }
}

final class GridView: UIView {
    private weak var terminal: Terminal?
    let input = TerminalInput()
    var openURL: ((URL) -> Void)?
    var activate: (() -> Void)?
    var overview: (() -> Void)?
    weak var zoom: TerminalZoom?
    weak var fleet: Fleet?
    private var acceptsWheel: Bool {
        guard let fleet, let terminal else { return false }
        return fleet.currentTerminal === terminal && fleet.showsDetail && !fleet.locked && !fleet.suspended
            && fleet.panel == nil && zoom?.visible != true && window?.windowScene?.activationState == .foregroundActive
    }
    var reduceMotion = false
    private var painter: GridPainter?
    private var active = false
    private var wantsKeyboard = false
    private var fitting: GridSize?
    private var lastRow: CGFloat = 0
    private var turningPage = false
    private var interrupted = false
    private let historyImages = HistoryImages()
    private let scrollSurface = ScrollSurface()
    private var program: ProgramScroll?
    private var recentBand: ProgramScroll.Band?
    private var clock: CADisplayLink?
    private var velocity = ScrollVelocity(speed: 0)
    private var dragging = false
    private var panTicket: UInt64?
    private var lastFrame: CFTimeInterval = 0
    private var stoppedByTouch = false
    private var scale: CGFloat { max(1, traitCollection.displayScale) }
    private var area: CGRect { bounds.insetBy(dx: 8, dy: 4) }

    init() {
        super.init(frame: .zero)
        clipsToBounds = true
        contentMode = .topLeft
        layer.needsDisplayOnBoundsChange = true
        isOpaque = true
        isAccessibilityElement = true
        accessibilityTraits = [.allowsDirectInteraction]
        addSubview(input)
        input.accessibilityIdentifier = "terminal-input"
        input.accessibilityLabel = String(localized: "Terminal input")
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
        addGestureRecognizer(tap)
        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched))
        addGestureRecognizer(pinch)
        let scroll = GridPan(target: self, action: #selector(scrolled))
        scroll.maximumNumberOfTouches = 1
        scroll.allowedScrollTypesMask = .all
        addGestureRecognizer(scroll)
        let hold = UILongPressGestureRecognizer(target: self, action: #selector(held))
        hold.minimumPressDuration = 0.33
        addGestureRecognizer(hold)
        let overview = UITapGestureRecognizer(target: self, action: #selector(twoFingers))
        overview.numberOfTouchesRequired = 2
        addGestureRecognizer(overview)
        let draw = UILongPressGestureRecognizer(target: self, action: #selector(drawShortcut(_:)))
        draw.minimumPressDuration = 0.4
        draw.numberOfTouchesRequired = 2
        addGestureRecognizer(draw)
        for direction: UISwipeGestureRecognizer.Direction in [.left, .right] {
            let swipe = UISwipeGestureRecognizer(target: self, action: #selector(switched(_:)))
            swipe.direction = direction
            swipe.numberOfTouchesRequired = 2
            swipe.require(toFail: pinch)
            addGestureRecognizer(swipe)
        }
        accessibilityCustomActions = [
            UIAccessibilityCustomAction(name: String(localized: "Next terminal")) { [weak self] _ in
                self?.terminal?.host?.cycle(1)
                return self?.terminal != nil
            },
            UIAccessibilityCustomAction(name: String(localized: "Previous terminal")) { [weak self] _ in
                self?.terminal?.host?.cycle(-1)
                return self?.terminal != nil
            },
        ]
        registerForTraitChanges([UITraitDisplayScale.self]) { (view: GridView, _: UITraitCollection) in
            guard let old = view.painter else { return }
            view.painter = GridPainter(theme: old.theme, type: old.type, scale: view.scale)
            view.setNeedsLayout()
            view.setNeedsDisplay()
        }
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    func configure(terminal: Terminal, active: Bool, theme: Theme, type: TypeSettings) {
        if self.terminal !== terminal {
            let transfer =
                active && terminal.keyboard && terminal.keepsControls && !terminal.isFinding
                && input.isFirstResponder && self.terminal?.host === terminal.host
            releaseInput(keepingKeyboard: transfer)
            self.terminal = terminal
            input.terminal = terminal
            if transfer {
                terminal.inputOwner = input
                input.holdsFocus = true
                wantsKeyboard = true
            }
            fitting = nil
            setNeedsLayout()
            setNeedsDisplay()
        }
        terminal.observe(self) { [weak self, weak terminal] in
            guard let self else { return }
            recentBand = nil
            program?.outputChanged()
            if program == nil && terminal?.pages.active != true { setNeedsDisplay() }
        }
        if self.active != active {
            self.active = active
            if active { accessibilityTraits.insert(.selected) } else { accessibilityTraits.remove(.selected) }
            setNeedsDisplay()
        }
        if painter?.theme != theme || painter?.type != type {
            painter = GridPainter(theme: theme, type: type, scale: scale)
            input.font = type.font()
            input.keyboardAppearance = theme.isDark ? .dark : .light
            backgroundColor = UIColor(rgb: theme.background)
            setNeedsLayout()
            setNeedsDisplay()
        }
        accessibilityLabel = terminal.facts.displayName
    }

    func setKeyboard(_ desired: Bool) {
        guard wantsKeyboard != desired || desired != input.isFirstResponder else { return }
        wantsKeyboard = desired
        DispatchQueue.main.async { [weak self] in self?.applyKeyboard() }
    }

    private func applyKeyboard() {
        guard window != nil else { return }
        isAccessibilityElement = !wantsKeyboard
        input.isAccessibilityElement = wantsKeyboard
        if wantsKeyboard && !input.isFirstResponder {
            _ = input.becomeFirstResponder()
        } else if !wantsKeyboard && input.isFirstResponder {
            input.resignFirstResponder()
        }
    }

    func releaseInput(keepingKeyboard: Bool = false) {
        cancelGlide(settle: true)
        turningPage = false
        recentBand = nil
        historyImages.reset()
        scrollSurface.clear()
        wantsKeyboard = false
        if terminal?.inputOwner === input { terminal?.inputOwner = nil }
        // Detach before dropping marked text. A partially composed
        // character must never leak to a different terminal.
        input.terminal = nil
        input.enabledForInput = false
        input.endInput()
        input.holdsFocus = keepingKeyboard
        if input.textStorage.length > 0 { input.text = "" }
        if !keepingKeyboard { input.resignFirstResponder() }
        terminal?.observe(self, nil)
        terminal = nil
    }

    override func willMove(toWindow newWindow: UIWindow?) {
        if newWindow == nil && terminal?.inputOwner === input {
            terminal?.inputOwner = nil
        }
        super.willMove(toWindow: newWindow)
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        applyKeyboard()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard let painter, let terminal, area.width >= 20, area.height >= 12 else { return }
        let dimensions = painter.fit(area, scale: scale)
        guard fitting != dimensions else { return }
        fitting = dimensions
        DispatchQueue.main.async { [weak self, weak terminal] in
            guard self?.terminal === terminal, self?.fitting == dimensions else { return }
            terminal?.fit(dimensions)
        }
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext(), let painter, let terminal else { return }
        ctx.setFillColor(UIColor(rgb: painter.theme.background).cgColor)
        ctx.fill(bounds)
        guard let screen = terminal.landing ?? terminal.visible, !area.isEmpty else {
            scrollSurface.clear()
            return
        }
        if terminal.pages.presenting {
            if !terminal.pages.active { updateReadingValue(screen) }
            showHistory(terminal)
            return
        }
        historyImages.reset()
        if program?.presenting == true { return }
        scrollSurface.clear()
        let caret = painter.draw(
            screen, in: area, using: ctx, selection: terminal.selection,
            match: terminal.match, cursor: active && !terminal.showingHistory, scale: scale)
        input.frame = CGRect(
            x: max(area.minX, min(area.maxX - 120, caret.minX)), y: max(0, caret.minY),
            width: min(area.width, 120), height: painter.cell.height * 1.5)
        #if DEBUG && targetEnvironment(simulator)
            if terminal.ready && screen === terminal.live { terminal.host?.testFrame?(terminal) }
        #endif
        updateReadingValue(screen)
    }

    private func showHistory(_ terminal: Terminal) {
        guard let painter else { return }
        historyImages.present(
            terminal.pages, on: self, surface: scrollSurface, painter: painter, area: area, scale: scale)
    }

    private func updateReadingValue(_ screen: Screen) {
        #if DEBUG && targetEnvironment(simulator)
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") { accessibilityValue = screen.text }
        #endif
        if UIAccessibility.isVoiceOverRunning { accessibilityValue = screen.text }
    }

    override var accessibilityFrame: CGRect {
        get {
            guard let window, let visible = terminal?.paneFrame, !visible.isEmpty else {
                return super.accessibilityFrame
            }
            // The hosting container can extend behind the navigation bar.
            // Only the visible grid accepts a direct interaction.
            let grid = convert(bounds, to: window)
            let region = visible.intersection(grid)
            return UIAccessibility.convertToScreenCoordinates(region.isEmpty ? grid : region, in: window)
        }
        set { super.accessibilityFrame = newValue }
    }

    override func accessibilityActivate() -> Bool {
        activate?()
        terminal?.keyboard.toggle()
        return true
    }

    private func hit(at point: CGPoint) -> GridProjection.Hit? {
        guard let painter, terminal?.landing == nil, let screen = terminal?.visible else { return nil }
        let adjusted = CGPoint(x: point.x, y: point.y + (terminal?.pages.rowAdjustment ?? 0) * rowHeight)
        return GridProjection(area, cell: painter.cell, columns: screen.columns, rows: screen.rows).hit(
            adjusted, scale: scale)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        stoppedByTouch = clock != nil && !dragging
        if stoppedByTouch && program?.stopSending() != true { cancelGlide(settle: true) }
        super.touchesBegan(touches, with: event)
    }

    @objc private func tapped(_ tap: UITapGestureRecognizer) {
        if stoppedByTouch || clock != nil || terminal?.pages.active == true {
            stoppedByTouch = false
            if program?.stopSending() != true { cancelGlide(settle: true) }
            return
        }
        guard let terminal else { return }
        if terminal.selection != nil {
            terminal.selection = nil
            return
        }
        let point = tap.location(in: self)
        if let screen = terminal.visible, let hit = hit(at: point) {
            let link = terminal.pages.link(
                hit.cell, in: screen, live: terminal.live, visualRow: (point.y - area.minY) / rowHeight)
            if !link.isEmpty, let target = WebAddress(link) {
                openURL?(target.url)
                return
            }
            if !active {
                activate?()
                return
            }
            if screen.tracksMouse && !terminal.showingHistory {
                terminal.send(screen.mouse(0, hit.cell, hit.x, hit.y) + screen.mouse(1, hit.cell, hit.x, hit.y))
                return
            }
        }
        if !active {
            activate?()
            return
        }
        guard terminal.keepsControls else { return }
        terminal.reclaimSize()
        if !Preferences.shared.keyBar.manual { terminal.keyboard = true }
    }

    @objc private func twoFingers() { overview?() }
    @objc private func drawShortcut(_ gesture: UILongPressGestureRecognizer) {
        if active, gesture.state == .began, terminal?.canType == true { terminal?.drawing = true }
    }
    @objc private func switched(_ gesture: UISwipeGestureRecognizer) {
        terminal?.host?.cycle(gesture.direction == .left ? 1 : -1)
    }

    @objc private func held(_ hold: UILongPressGestureRecognizer) {
        guard let terminal, let p = hit(at: hold.location(in: self))?.cell else { return }
        if hold.state == .began {
            cancelGlide(settle: true)
            if terminal.pages.parked { terminal.stopMomentum() }
            if !active { activate?() }
            if Preferences.shared.haptics { UISelectionFeedbackGenerator(view: self).selectionChanged() }
            terminal.selection = (p, p)
        } else if hold.state == .changed, let (a, _) = terminal.selection {
            terminal.selection = (a, p)
        }
    }

    // UIKit dispatches both touches to this grid when they start in
    // one pane. The SwiftUI recognizer handles a pinch across siblings.
    @objc private func pinched(_ pinch: UIPinchGestureRecognizer) {
        guard let terminal, let host = terminal.host, let zoom, !zoom.open else { return }
        if pinch.state == .began {
            cancelGlide(settle: true)
        }
        let p = pinch.location(in: self)
        let origin = terminal.paneFrame?.origin ?? .zero
        zoom.track(
            pinch.state, point: CGPoint(x: p.x + origin.x, y: p.y + origin.y),
            scale: pinch.scale, speed: pinch.velocity, on: host, reduce: reduceMotion)
    }

    private var rowHeight: CGFloat {
        guard let painter, let screen = terminal?.visible else { return 1 }
        let ratio = GridProjection(area, cell: painter.cell, columns: screen.columns, rows: screen.rows).ratio
        return max(1, painter.cell.height * ratio)
    }

    private func tick() {
        guard clock == nil else { return }
        lastFrame = 0
        let display = CADisplayLink(target: ScrollClock(self), selector: #selector(ScrollClock.frame(_:)))
        let rate = Float(window?.windowScene?.screen.maximumFramesPerSecond ?? 60)
        display.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, rate), maximum: rate, preferred: rate)
        display.add(to: .main, forMode: .common)
        clock = display
    }

    private func cancelGlide(settle: Bool) {
        clock?.invalidate()
        clock = nil
        if dragging { interrupted = true }
        if program != nil {
            program = nil
            // Remove the overlay in draw(_:) together with its replacement.
            // The UIView backing store can still contain the pre-drag grid.
            setNeedsDisplay()
        }
        dragging = false
        velocity = .init(speed: 0)
        defer { panTicket = nil }
        if settle, let terminal, panTicket == terminal.scrollGeneration, terminal.pages.active { terminal.finishPan() }
    }

    func animateScroll(_ link: CADisplayLink) {
        guard let terminal, window != nil, clock === link else {
            cancelGlide(settle: false)
            return
        }
        let dt = min(
            1.0 / 20, lastFrame == 0 ? link.targetTimestamp - link.timestamp : link.targetTimestamp - lastFrame)
        lastFrame = link.targetTimestamp
        if let program {
            guard active, acceptsWheel, program.valid(for: terminal, painter: painter, area: area) else {
                cancelGlide(settle: false)
                return
            }
            if !program.frame(on: self, surface: scrollSurface, terminal: terminal, dt: dt) {
                recentBand = program.settledBand
                cancelGlide(settle: false)
            }
            return
        }
        guard panTicket == terminal.scrollGeneration, terminal.pages.active else {
            cancelGlide(settle: false)
            return
        }
        let pages = terminal.pages
        let prior = pages.offset
        let coast = !dragging && abs(velocity.speed) > 35
        let step = coast ? velocity.travel(seconds: dt) / rowHeight : 0
        let position = pages.move(step, on: terminal, elapsed: dt)
        if position != prior { showHistory(terminal) }
        if !dragging && !pages.waiting && (pages.atEdge || !coast || pages.blocked) {
            cancelGlide(settle: true)
        }
    }

    @objc private func scrolled(_ pan: GridPan) {
        guard let terminal, let host = terminal.host else { return }
        let delta = pan.translation(in: self)
        if pan.state == .began {
            turningPage = false
            if active, pan.numberOfTouches == 1, let screen = terminal.visible, let zoom {
                let here = pan.location(in: self)
                let start = CGPoint(x: here.x - delta.x, y: here.y - delta.y)
                let ownsScroll =
                    screen.alternate || screen.tracksMouse || terminal.showingHistory || terminal.pages.active
                // On touch devices a pan commonly begins with zero
                // displacement. Velocity is available on that very frame.
                let direction = delta == .zero ? pan.velocity(in: self) : delta
                if let side = PaneSlide.direction(
                    translation: direction, start: start, size: bounds.size,
                    scrollable: ownsScroll || screen.first > 0, atLiveBottom: !ownsScroll),
                    zoom.startSlide(side, terminal: terminal, reduce: reduceMotion)
                {
                    cancelGlide(settle: true)
                    turningPage = true
                }
            }
        }
        if turningPage {
            zoom?.slide(pan.state, translation: delta, speed: pan.velocity(in: self), on: host)
            if pan.state != .began && pan.state != .changed { turningPage = false }
            return
        }
        guard let screen = terminal.visible else { return }
        switch pan.state {
        case .began:
            if !active { activate?() }
            terminal.reclaimSize()
            let point = hit(at: pan.contact ?? pan.location(in: self))
            pan.sendsWheel =
                !terminal.showingHistory && screen.routesPanToProgram(terminal.facts, direct: pan.contact != nil)
            let continuing =
                pan.sendsWheel && active && acceptsWheel && !reduceMotion
                && program?.valid(for: terminal, painter: painter, area: area) == true
                && point.map { program?.continueDrag(at: $0) == true } == true
            if !continuing { cancelGlide(settle: false) }
            interrupted = false
            if let contact = pan.contact {
                let p = pan.location(in: self)
                pan.setTranslation(CGPoint(x: p.x - contact.x, y: p.y - contact.y), in: self)
            }
            lastRow = 0
            if terminal.selection != nil { terminal.selection = nil }
            if continuing {
                dragging = true
            } else if pan.sendsWheel, let painter, let point,
                let scroll = ProgramScroll(
                    terminal, grid: screen, hit: point, painter: painter, area: area, scale: scale, rowHeight: rowHeight
                )
            {
                if !reduceMotion, let recentBand { scroll.use(recentBand) }
                recentBand = nil
                program = scroll
                dragging = true
                tick()
            } else if !pan.sendsWheel && !screen.alternate && terminal.beginPan() {
                panTicket = terminal.scrollGeneration
                dragging = true
                tick()
            }
            fallthrough
        case .changed:
            guard !interrupted else { return }
            let translation = pan.translation(in: self).y
            let dy = translation - lastRow
            if let program {
                lastRow = translation
                if !acceptsWheel || !program.valid(for: terminal, painter: painter, area: area)
                    || !program.move(dy, terminal: terminal)
                {
                    cancelGlide(settle: false)
                }
            } else if let panTicket {
                guard terminal.scrollGeneration == panTicket && terminal.pages.active else { return }
                lastRow = translation
                let previous = terminal.pages.offset
                if terminal.pages.move(-dy / rowHeight, on: terminal) != previous { showHistory(terminal) }
            } else {
                let n = Int(dy / rowHeight)
                guard n != 0 else { return }
                lastRow += CGFloat(n) * rowHeight
                if pan.sendsWheel {
                    guard acceptsWheel, screen.tracksMouse, !terminal.showingHistory,
                        let hit = hit(at: pan.location(in: self))
                    else { return }
                    terminal.sendWheel(n, on: screen, at: hit)
                } else if screen.alternate || screen.first > 0 || terminal.showingHistory {
                    guard !screen.alternate || !screen.tracksMouse else { return }
                    terminal.scroll(lines: -n)
                }
            }
        case .ended:
            let final = pan.translation(in: self).y - lastRow
            if let program {
                guard acceptsWheel, program.valid(for: terminal, painter: painter, area: area),
                    program.move(final, terminal: terminal)
                else {
                    cancelGlide(settle: false)
                    return
                }
                dragging = false
                let speed = pan.rested ? 0 : pan.velocity(in: self).y
                program.release(speed: speed, reduceMotion: reduceMotion)
                return
            }
            guard dragging, panTicket == terminal.scrollGeneration else { return }
            if final != 0 {
                terminal.pages.move(-final / rowHeight, on: terminal)
                showHistory(terminal)
            }
            dragging = false
            let speed =
                pan.rested ? 0 : ScrollRelease.speed(-pan.velocity(in: self).y, displacement: -delta.y, row: rowHeight)
            velocity = ScrollVelocity(
                speed: reduceMotion ? 0 : speed,
                rate: UIScrollView.DecelerationRate.normal.rawValue)
            lastFrame = 0
            if reduceMotion { cancelGlide(settle: true) }
        case .cancelled, .failed: cancelGlide(settle: true)
        default: break
        }
    }
}
