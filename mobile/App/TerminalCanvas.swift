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
    let paste: (String) -> Void
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeUIView(context: Context) -> GridView { GridView() }

    func updateUIView(_ view: GridView, context: Context) {
        view.configure(terminal: terminal, active: active, theme: theme, type: type)
        view.openURL = openURL
        view.activate = activate
        view.fleet = fleet
        view.reduceMotion = reduceMotion
        view.input.pasteText = paste
        view.input.holdsFocus = active && terminal.keepsControls
        view.input.enabledForInput = active && terminal.canType
        view.alpha = terminal.asleep ? Terminal.sleeps : 1
        if !fleet.covered { view.setKeyboard(active && terminal.takesKeys) }
    }

    static func dismantleUIView(_ view: GridView, coordinator: ()) { view.releaseInput() }
}

/// A real text input view gives iOS control of marked text, dictation and
/// autocorrection boundaries. Only committed graphemes reach the Terminal.
final class TerminalInput: UITextView, UITextViewDelegate {
    weak var terminal: Terminal?
    weak var fleet: Fleet?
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
        fleet?.hand.key()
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
            // The field over the keys took it, and the keyboard is still up;
            // or what stands over the session, which gives it back.
            if terminal.keyboard && !terminal.composing && fleet?.covered != true && !isAsked {
                terminal.keyboard = false
            }
        }
    }

    override func paste(_ sender: Any?) {
        guard enabledForInput, terminal?.canType == true else {
            terminal?.rejectInput()
            return
        }
        if let value = UIPasteboard.general.string { pasteText?(value) }
    }

    override func copy(_ sender: Any?) { terminal?.copySelection() }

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

    /// Whether a key is meant for the program: one with ⌘ is the window's, and
    /// ⌃, ⇧, ⌥ or ⌘ pressed first says nothing yet.
    static func types(_ key: UIKeyboardHIDUsage, _ flags: UIKeyModifierFlags) -> Bool {
        !flags.contains(.command)
            && !(UIKeyboardHIDUsage.keyboardLeftControl.rawValue...UIKeyboardHIDUsage.keyboardRightGUI.rawValue)
                .contains(key.rawValue)
    }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        fleet?.hand.key()
        if presses.contains(where: { $0.key?.keyCode == .keyboardDeleteOrBackspace }) {
            deletion = .hardware
        }
        guard enabledForInput, terminal?.canType == true else {
            // The window's shortcuts, such as ⌘1, go on where nothing can be
            // typed: while another tab opens, this one comes, or its computer
            // is away. Consuming Command here also swallows the chord.
            let typed = presses.filter { $0.key.map { Self.types($0.keyCode, $0.modifierFlags) } ?? true }
            if typed.count < presses.count { super.pressesBegan(presses.subtracting(typed), with: event) }
            if !typed.isEmpty { terminal?.rejectInput() }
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
        // Nobody is there who would scroll where the agent sleeps: the finger
        // reads what the screen has.
        guard tracksMouse, !facts.sleep.off else { return false }
        guard direct, !alternate else { return true }
        // An inline Antigravity prompt can request mouse clicks while its
        // transcript still lives in the terminal's normal scrollback.
        let agent = facts.app.isEmpty ? facts.program.split(separator: "/").last?.lowercased() : facts.app.lowercased()
        return agent != "antigravity" && agent != "agy"
    }
}

/// UIKit can report the velocity from the last move even after the
/// finger came to rest. Use touch timestamps so a stalled main thread
/// or network delay cannot turn a deliberate flick into a hold.
struct VerticalRelease {
    private var last: (y: CGFloat, time: TimeInterval)?

    mutating func sample(y: CGFloat, at time: TimeInterval) {
        guard y.isFinite && time.isFinite else { return }
        if let last, abs(y - last.y) < 1.5 || time < last.time { return }
        last = (y, time)
    }

    func held(y: CGFloat, at time: TimeInterval) -> Bool {
        guard let last else { return false }
        return abs(y - last.y) < 1.5 && time - last.time >= 0.095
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
    private let scroll = GridPan()
    private let hold = UILongPressGestureRecognizer()
    private weak var terminal: Terminal?
    let input = TerminalInput()
    var openURL: ((URL) -> Void)?
    var activate: (() -> Void)?
    weak var fleet: Fleet? { didSet { input.fleet = fleet } }
    private var acceptsWheel: Bool {
        guard let fleet, let terminal else { return false }
        return fleet.currentTerminal === terminal && fleet.showsDetail && !fleet.locked && !fleet.suspended
            && fleet.panel == nil && window?.windowScene?.activationState == .foregroundActive
    }
    var reduceMotion = false
    private var painter: GridPainter?
    private var active = false
    private var wantsKeyboard = false
    private var fitting: GridSize?
    private var lastRow: CGFloat = 0
    private var interrupted = false
    private let historyRows = HistoryRows()
    private let pictures = RowPictures()
    private let surface = ReelSurface()
    private var program: ProgramScroll?
    /// What the last drag over a program saw of its text.
    private var memory: ProgramScroll.Memory?
    /// What is above its screen, as the computer told it.
    private let above = RowsAbove()
    /// How fast the history went as a finger stopped it: a flick after it adds up.
    private var caught: (speed: CGFloat, time: CFTimeInterval)?
    private var clock: CADisplayLink?
    private var velocity = ScrollVelocity(speed: 0)
    /// What a finger went before that was a drag of the history.
    private var owed = Owed()
    private var begins = false
    private var dragging = false
    private var panTicket: UInt64?
    private var lastFrame: CFTimeInterval = 0
    private var stoppedByTouch = false
    /// A finger tapped text to which its program is on its way yet: on its own screen
    /// another row stands there.
    private struct Waiting {
        let place: CGFloat
        let tap: CGPoint
        let time = CACurrentMediaTime()
    }
    private var waiting: Waiting?
    /// So long a tap waits. After that nobody expects anything of it.
    private static let patience = 3.0
    /// A finger marks some of the text: what stays marked wherever it goes, where it is, and
    /// how far from there the end is that goes with it.
    private struct Marking {
        var text: TerminalMark.Text
        var first, last: TerminalMark.Place
        var point: CGPoint
        var off = CGVector.zero
        /// The row of the screen that it began on.
        var began: Int?
    }
    private var marking: Marking? {
        didSet {
            if oldValue == nil, let marking {
                loupe = UITextLoupeSession.begin(at: marking.point, fromSelectionWidgetView: nil, in: self)
            } else if marking == nil {
                pull.ended()
                loupe?.invalidate()
                loupe = nil
            }
        }
    }
    private var loupe: UITextLoupeSession?
    private lazy var pull = EdgePull { [weak self] depth, seconds in self?.goOn(depth, seconds) }
    private let markView = TerminalMarkView()
    /// What is marked as it is shown, and in which text: a program that shows another one, or
    /// takes a screen of its own, has none of those rows.
    private var marked: TerminalMark?
    private var markedIn: (texts: Int, alternate: Bool) = (0, false)
    /// The rows of a screen as they were read last.
    private var read: (screen: Screen, fed: UInt64, rows: [DrawnRow])?
    private let planes = GridPlanes()
    /// Which way the history goes: less than 0 while older rows come.
    private var way = -1
    /// How far a page of the history that is higher than the view is pulled
    /// down from its last rows, and the match it was last pulled to.
    private var pulled: CGFloat = 0
    private var pulledTo: Match?
    /// Where in the window the view's top was as its rows were last placed.
    private var stood: CGFloat?
    private var scale: CGFloat { max(1, traitCollection.displayScale) }
    private var area: CGRect { bounds.insetBy(dx: 8, dy: 4) }

    init() {
        super.init(frame: .zero)
        clipsToBounds = true
        isOpaque = true
        isAccessibilityElement = true
        accessibilityTraits = [.allowsDirectInteraction]
        for plane in [planes.back, planes.front] {
            plane.paint = { [weak self] in self?.paint($0) }
            addSubview(plane)
        }
        addSubview(input)
        addSubview(markView)
        markView.took = { [weak self] in self?.took(last: $0, at: $1) }
        markView.goes = { [weak self] in self?.marks(to: $0) }
        markView.left = { [weak self] in self?.lifted() }
        input.accessibilityIdentifier = "terminal-input"
        input.accessibilityLabel = String(localized: "Terminal input")
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
        addGestureRecognizer(tap)
        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched))
        addGestureRecognizer(pinch)
        scroll.addTarget(self, action: #selector(scrolled))
        scroll.maximumNumberOfTouches = 1
        scroll.allowedScrollTypesMask = .all
        addGestureRecognizer(scroll)
        hold.addTarget(self, action: #selector(held))
        hold.minimumPressDuration = 0.33
        addGestureRecognizer(hold)
        accessibilityCustomActions = [
            UIAccessibilityCustomAction(name: String(localized: "Next Terminal")) { [weak self] _ in
                self?.terminal?.host?.cycle(1)
                return self?.terminal != nil
            },
            UIAccessibilityCustomAction(name: String(localized: "Previous Terminal")) { [weak self] _ in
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
                active && terminal.takesKeys && input.isFirstResponder && self.terminal?.host === terminal.host
            releaseInput(keepingKeyboard: transfer)
            self.terminal = terminal
            input.terminal = terminal
            terminal.input = input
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
            if terminal?.selection != marked { return markChanged() }
            program?.outputChanged()
            if program != nil {
                // It stands for what is marked in it, and goes on with the program.
                tick()
            } else if terminal?.pages.active != true {
                setNeedsDisplay()
            }
            lookBelow()
            lookAbove()
        }
        if self.active != active {
            self.active = active
            if active { accessibilityTraits.insert(.selected) } else { accessibilityTraits.remove(.selected) }
            setNeedsDisplay()
            if active { lookAbove() }
        }
        if painter?.theme != theme || painter?.type != type {
            painter = GridPainter(theme: theme, type: type, scale: scale)
            input.font = type.font()
            input.keyboardAppearance = theme.isDark ? .dark : .light
            backgroundColor = UIColor(rgb: theme.background)
            for plane in [planes.back, planes.front] { plane.backgroundColor = backgroundColor }
            setNeedsLayout()
            setNeedsDisplay()
        }
        accessibilityLabel = terminal.called
    }

    func setKeyboard(_ desired: Bool) {
        guard wantsKeyboard != desired || desired != input.isFirstResponder else { return }
        wantsKeyboard = desired
        DispatchQueue.main.async { [weak self] in self?.applyKeyboard() }
    }

    private func applyKeyboard() {
        guard window != nil, fleet?.covered != true else { return }
        if isAsked {
            // What the session wants meanwhile, it has once that is answered.
            return DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in self?.applyKeyboard() }
        }
        isAccessibilityElement = !wantsKeyboard
        input.isAccessibilityElement = wantsKeyboard
        if wantsKeyboard && !input.isFirstResponder {
            _ = input.becomeFirstResponder()
        } else if !wantsKeyboard && input.isFirstResponder {
            input.resignFirstResponder()
        }
    }

    func releaseInput(keepingKeyboard: Bool = false) {
        marking = nil
        cancelGlide(settle: true)
        memory = nil
        above.forget()
        terminal?.onAnew = nil
        historyRows.reset()
        surface.clear()
        wantsKeyboard = false
        if terminal?.inputOwner === input { terminal?.inputOwner = nil }
        if terminal?.input === input { terminal?.input = nil }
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
        (marked, read) = (nil, nil)
        markView.clear()
    }

    override func willMove(toWindow newWindow: UIWindow?) {
        if newWindow == nil && terminal?.inputOwner === input {
            terminal?.inputOwner = nil
        }
        super.willMove(toWindow: newWindow)
    }

    /// The back swipe from the screen's edge comes first: the terminal's
    /// pan waits until it fails, which it does at once away from the edge.
    private func yieldToBackSwipe() {
        var next = self.next
        while let responder = next {
            if let navigation = responder as? UINavigationController,
                let back = navigation.interactivePopGestureRecognizer
            {
                scroll.require(toFail: back)
                return
            }
            next = responder.next
        }
    }

    override func didMoveToWindow() {
        if window != nil { yieldToBackSwipe() }
        super.didMoveToWindow()
        applyKeyboard()
    }

    override func setNeedsDisplay() {
        arrange()
        planes.front.setNeedsDisplay()
        showMark()
    }

    /// The motion in which the view's lower edge goes where it belongs. One
    /// that turned round on its way has several: the last has not begun yet,
    /// or is the latest to have begun.
    private var edge: CABasicAnimation? {
        let all = (layer.animationKeys() ?? []).filter { $0.hasPrefix("bounds") }
            .compactMap { layer.animation(forKey: $0) as? CABasicAnimation }
        return all.first { $0.beginTime == 0 } ?? all.max { $0.beginTime < $1.beginTime }
    }

    /// Puts the rows where they will be once the computer has made its screen
    /// as high as the view. Whether they are to be drawn anew for it. A screen
    /// that another viewer gave its width is seen whole.
    @discardableResult
    private func arrange(as edge: CABasicAnimation? = nil) -> Bool {
        guard let painter, let terminal, area.width >= 20, area.height >= 12,
            let screen = terminal.shown
        else { return false }
        let room = painter.fit(area, scale: scale)
        let row = painter.cell.height
        let own = !terminal.previewOnly && screen.columns == room.columns
        let waits = own && screen.rows != room.rows
        let live = terminal.holds || !terminal.showingHistory
        var top = area.minY
        if !waits {
            pulled = 0
        } else if live {
            top -= CGFloat(screen.standing(older: terminal.olderRows).leaving(Int(room.rows))) * row
        } else {
            top -= rise(of: screen, over: Int(screen.rows) - Int(room.rows), row: row)
        }
        let place = CGRect(
            x: 0, y: top, width: bounds.width, height: waits ? CGFloat(screen.rows) * row + 1 : area.height)
        // What is over the view can leave, or come, as the keyboard does: its
        // top is elsewhere at once, or in a motion of its own, and the rows go
        // on from where they stood.
        let stands = convert(CGPoint.zero, to: nil).y
        let lift = edge == nil ? 0 : (stood ?? stands) - stands - layer.setOff
        stood = stands
        return planes.put(screen, at: place, lift: lift, own: own, waits: waits, as: edge, row: row) {
            live ? terminal.pages.above(screen).map { ($0, Int(screen.first - $0.first)) } : nil
        }
    }

    /// How far a page of the history stands above a view that is lower by
    /// `over` rows: the computer's screen stays as high while it is read. Its
    /// last rows are seen; a match that is found in it, wherever it is; and
    /// its first rows, once they are pulled down.
    private func rise(of page: Screen, over: Int, row: CGFloat) -> CGFloat {
        let most = CGFloat(max(0, over)) * row
        if let match = terminal?.match, match != pulledTo, match.first.row >= page.first,
            match.first.row - page.first < UInt64(page.rows)
        {
            pulledTo = match
            pulled = most - CGFloat(max(1, match.first.row - page.first) - 1) * row
        }
        pulled = max(0, min(most, pulled))
        return ((most - pulled) * scale).rounded() / scale
    }

    /// Moves the history by `points`, down to older rows. Where a page is
    /// higher than the view, its first rows come down once there are no older
    /// ones, and leave again before newer ones come.
    func move(_ points: CGFloat, on terminal: Terminal, elapsed: TimeInterval = 0) {
        let pages = terminal.pages
        let (offset, before) = (pages.offset, pulled)
        var left = points
        if left < 0, pulled > 0 {
            let step = min(pulled, -left)
            pulled -= step
            left += step
        }
        let target = pages.target
        pages.move(-left / rowHeight, on: terminal, elapsed: elapsed)
        if left > 0, planes.waits, pages.atStart {
            pulled += max(0, left - (target - pages.target) * rowHeight)
        }
        if pulled != before { arrange() }
        if pages.offset != offset || pulled != before { showHistory(terminal) }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if arrange(as: edge) { planes.front.setNeedsDisplay() }
        if markView.frame != bounds { markView.frame = bounds }
        // A program's text that stands for what is marked in it was laid for the old size.
        if program != nil { tick() }
        showMark()
        guard let painter, let terminal, area.width >= 20, area.height >= 12 else { return }
        let dimensions = painter.fit(area, scale: scale)
        DispatchQueue.main.async { [weak self] in self?.lookBelow() }
        guard fitting != dimensions else { return }
        fitting = dimensions
        DispatchQueue.main.async { [weak self, weak terminal] in
            guard self?.terminal === terminal, self?.fitting == dimensions else { return }
            terminal?.fit(dimensions)
        }
    }

    private func paint(_ plane: GridPlane) {
        guard let ctx = UIGraphicsGetCurrentContext(), let painter, let terminal else { return }
        ctx.setFillColor(UIColor(rgb: painter.theme.background).cgColor)
        ctx.fill(plane.bounds)
        guard plane === planes.front else {
            if let screen = plane.screen {
                _ = painter.draw(screen, in: plane.area, using: ctx, match: nil, cursor: false, scale: scale)
            }
            return
        }
        guard let screen = terminal.shown, !area.isEmpty else {
            surface.clear()
            return
        }
        if terminal.pages.presenting {
            if !terminal.pages.active { updateReadingValue(screen) }
            showHistory(terminal)
            return
        }
        historyRows.reset()
        if program?.shows == true { return }
        surface.clear()
        let caret = painter.draw(
            screen, in: plane.area, using: ctx, match: terminal.match, cursor: active && !terminal.showingHistory,
            scale: scale)
        input.frame = CGRect(
            x: max(area.minX, min(area.maxX - 120, caret.minX)), y: max(0, plane.frame.minY + caret.minY),
            width: min(area.width, 120), height: painter.cell.height * 1.5)
        #if DEBUG && targetEnvironment(simulator)
            if terminal.ready && screen === terminal.live { terminal.host?.testFrame?(terminal) }
        #endif
        updateReadingValue(screen)
    }

    /// So long of each frame goes into pictures of rows that come next.
    private static let ahead: CFTimeInterval = 0.0025

    private func showHistory(_ terminal: Terminal) {
        guard let painter else { return }
        historyRows.show(
            terminal.pages, on: self, surface: surface, pictures: pictures, painter: painter,
            area: planes.front.frame.insetBy(dx: 8, dy: 0), scale: scale, ahead: way,
            until: CACurrentMediaTime() + Self.ahead)
        showMark()
    }

    /// The rows in sight get their pictures while a finger is down that may
    /// drag them, so that its first step has none to draw.
    private func warm() {
        guard clock == nil, let painter, let terminal, !terminal.pages.active,
            let screen = terminal.shown, screen.rows > 0
        else { return }
        let deadline = CACurrentMediaTime() + Self.ahead
        pictures.wake()
        pictures.begin(painter, scale: scale, ratio: rowHeight / painter.cell.height)
        let rows = painter.rows(of: screen)
        pictures.warm(from: 0, by: 1, count: rows.count, until: deadline) { rows[$0] }
        pictures.rest()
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
        terminal?.toggleKeyboard()
        return true
    }

    private func hit(at point: CGPoint) -> GridProjection.Hit? {
        guard let painter, terminal?.holds == false, let screen = terminal?.visible else { return nil }
        let front = planes.front
        let adjusted = CGPoint(
            x: point.x, y: point.y - front.top + (terminal?.pages.rowAdjustment ?? 0) * rowHeight)
        return GridProjection(front.area, cell: painter.cell, columns: screen.columns, rows: screen.rows).hit(
            adjusted, scale: scale)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        // Text that stands is not stopped, though the program is on its way there yet.
        stoppedByTouch = clock != nil && !dragging && program?.stands != true
        waiting = nil
        if stoppedByTouch {
            if let program {
                program.hold()
            } else {
                let speed = velocity.speed
                cancelGlide(settle: true)
                caught = (speed, CACurrentMediaTime())
            }
        } else {
            warm()
        }
        super.touchesBegan(touches, with: event)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        warm()
        super.touchesMoved(touches, with: event)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesEnded(touches, with: event)
        letGo()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesCancelled(touches, with: event)
        letGo()
    }

    /// A finger that stopped the text holds it. It marks nothing, however long it stays:
    /// it can still go on to drag that text.
    override func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
        if recognizer === hold, stoppedByTouch { return false }
        return super.gestureRecognizerShouldBegin(recognizer)
    }

    /// Text that is at rest is shown as its program has it: what the finger does next
    /// is not for that text.
    private func handOver() {
        guard let program, program.isStill else { return }
        memory = program.memory
        cancelGlide(settle: false)
    }

    /// A finger that stopped the text and did not drag it lets it come to rest. A
    /// drag that begins takes the touches away from the view, too.
    private func letGo() {
        guard program != nil else { return }
        DispatchQueue.main.async { [weak self] in
            if let self, !dragging, marking == nil { program?.letGo() }
        }
    }

    /// The program has come to the text that is shown: what a finger tapped there meanwhile is
    /// its own now.
    private func give(_ waiting: Waiting) {
        if CACurrentMediaTime() - waiting.time <= Self.patience { touched(at: waiting.tap) }
    }

    @objc private func tapped(_ tap: UITapGestureRecognizer) {
        if !stoppedByTouch, let terminal, terminal.selection != nil {
            terminal.selection = nil
            return
        }
        if !stoppedByTouch { handOver() }
        if !stoppedByTouch, let program {
            waiting = Waiting(place: program.place, tap: tap.location(in: self))
            return
        }
        if stoppedByTouch || clock != nil || terminal?.pages.active == true {
            stoppedByTouch = false
            if let program { program.letGo() } else { cancelGlide(settle: true) }
            return
        }
        touched(at: tap.location(in: self))
    }

    private func touched(at point: CGPoint) {
        guard let terminal else { return }
        // Whoever touches it has it, whatever else the tap is for.
        if active { terminal.reclaimSize() }
        if let screen = terminal.visible, let hit = hit(at: point) {
            let link = terminal.pages.link(
                hit.cell, in: screen, live: terminal.live, visualRow: (point.y - planes.front.top) / rowHeight)
            if !link.isEmpty, let target = WebAddress(link) {
                openURL?(target.url)
                return
            }
            if !active {
                activate?()
                return
            }
            if terminal.composing {
                showOrHideKeyboard(terminal)
                return
            }
            if screen.tracksMouse && !terminal.showingHistory && !terminal.asleep {
                terminal.send(screen.mouse(0, hit.cell, hit.x, hit.y) + screen.mouse(1, hit.cell, hit.x, hit.y))
                return
            }
        }
        if !active {
            activate?()
            return
        }
        if terminal.composing {
            showOrHideKeyboard(terminal)
            return
        }
        guard terminal.keepsControls else { return }
        if !Preferences.shared.keyBar.manual { terminal.keyboard = true }
    }

    /// While a command is written in the field over the keys, a tap here is
    /// not the program's: it puts the keyboard away, to read more of the
    /// screen, or brings it back.
    private func showOrHideKeyboard(_ terminal: Terminal) {
        if terminal.keyboard || !Preferences.shared.keyBar.manual { terminal.toggleKeyboard() }
    }

    // MARK: Marking some of the text

    @objc private func held(_ hold: UILongPressGestureRecognizer) {
        let point = hold.location(in: self)
        switch hold.state {
        case .began: mark(at: point)
        case .changed: marks(to: point)
        default: lifted()
        }
    }

    /// How the rows of a text stand in the view now.
    private func lie(_ text: TerminalMark.Text) -> TextLie? {
        guard let painter, let terminal, !terminal.holds, let screen = terminal.visible, !area.isEmpty else { return nil }
        let height = rowHeight
        let cell = CGSize(width: painter.cell.width * height / painter.cell.height, height: height)
        if text == .scrolled {
            guard let program else { return nil }
            let (band, place) = (program.band, program.place)
            let row = Int((CGFloat(band.lowerBound) - place).rounded(.down))
            return TextLie(
                row: row, y: area.minY + (CGFloat(row) + place) * height, cell: cell, columns: program.width,
                area: CGRect(
                    x: area.minX, y: area.minY + CGFloat(band.lowerBound) * height, width: area.width,
                    height: CGFloat(band.count) * height))
        }
        let front = planes.front.frame.insetBy(dx: 8, dy: 0)
        let pages = terminal.pages
        let (row, above) = pages.presenting ? pages.leading : (screen.first, 0)
        return TextLie(
            row: Int(clamping: row), y: front.minY - above * height, cell: cell, columns: Int(screen.columns),
            area: front.intersection(area))
    }

    /// What stands in the columns of a row, if that is here.
    private func cells(_ row: Int, _ text: TerminalMark.Text) -> [String?]? {
        guard let terminal, let painter else { return nil }
        if text == .scrolled { return program?.ink(row)?.cells }
        let page = terminal.pages.presenting ? terminal.pages.page(of: UInt64(clamping: row)) : nil
        guard let screen = page ?? terminal.visible else { return nil }
        if read?.screen !== screen || read?.fed != screen.fed { read = (screen, screen.fed, painter.rows(of: screen)) }
        let index = row - Int(clamping: screen.first)
        return read.flatMap { $0.rows.indices.contains(index) ? $0.rows[index].ink.cells : nil }
    }

    /// The text of a program that scrolls it by itself, if it is there. What is marked in it
    /// goes along with that; what stands beside it is marked as on any screen.
    private func program(under hit: GridProjection.Hit, _ terminal: Terminal, _ screen: Screen) -> ProgramScroll? {
        let row = Int(hit.cell.row)
        if program?.valid(for: terminal, painter: painter, area: area) != true {
            cancelGlide(settle: true)
            guard !terminal.showingHistory, screen.routesPanToProgram(terminal.facts, direct: true), !planes.waits,
                memory?.scrolls(row, of: screen) != false, let painter,
                let scroll = ProgramScroll(
                    terminal, grid: screen, hit: hit, painter: painter, area: area, rowHeight: rowHeight, memory: memory)
            else { return nil }
            scrolls(scroll, terminal)
        }
        guard program?.rows?.contains(row) != false else { return nil }
        program?.hold()
        tick()
        return program
    }

    private func scrolls(_ scroll: ProgramScroll, _ terminal: Terminal) {
        memory = nil
        program = scroll
        terminal.onFrame = { [weak self] in self?.program?.frameEnded() }
        terminal.onAnew = { [weak self] before, next in
            self?.memory?.over(next, in: before)
            self?.program?.over(next, in: before)
        }
    }

    /// A finger is held on it: the word there is marked, and it goes on from that.
    private func mark(at point: CGPoint) {
        guard let terminal, let screen = terminal.visible, let hit = hit(at: point) else { return }
        if !active { activate?() }
        planes.settle()
        waiting = nil
        let text = program(under: hit, terminal, screen) == nil ? TerminalMark.Text.printed : .scrolled
        guard let place = lie(text)?.place(point) else { return }
        let word = cells(place.row, text).map { TerminalMark.Cells.word($0, at: place.col) } ?? place.col...place.col
        if Preferences.shared.haptics { UISelectionFeedbackGenerator(view: self).selectionChanged() }
        marking = Marking(
            text: text, first: .init(row: place.row, col: word.lowerBound),
            last: .init(row: place.row, col: word.upperBound), point: point, began: Int(hit.cell.row))
        markedIn = (program?.texts ?? 0, screen.alternate)
        terminal.markedRows = [:]
        marks(to: point)
    }

    /// An end of what is marked is held.
    private func took(last: Bool, at point: CGPoint) {
        guard let mark = terminal?.selection, let lie = lie(mark.text) else { return }
        let end = lie.middle(last ? mark.last : mark.first)
        let other = last ? mark.first : mark.last
        marking = Marking(
            text: mark.text, first: other, last: other, point: point,
            off: CGVector(dx: end.x - point.x, dy: end.y - point.y))
        if mark.text == .scrolled {
            program?.hold()
            tick()
        }
    }

    /// The finger that marks is here now.
    private func marks(to point: CGPoint) {
        marking?.point = point
        extend()
        if let text = marking?.text, let area = lie(text)?.area {
            pull.moved(point.y, from: area.minY, to: area.maxY, on: self)
        }
    }

    /// As far as the finger is, and what it began with.
    private func extend() {
        guard let terminal, let marking, let lie = lie(marking.text) else { return }
        let text = marking.text
        let here = lie.place(CGPoint(x: marking.point.x + marking.off.dx, y: marking.point.y + marking.off.dy))
        let one = cells(here.row, text).map { TerminalMark.Cells.character($0, at: here.col) } ?? here.col...here.col
        let mark = TerminalMark(
            text: text, first: min(marking.first, .init(row: here.row, col: one.lowerBound)),
            last: max(marking.last, .init(row: here.row, col: one.upperBound)))
        if mark != terminal.selection { terminal.selection = mark }
        keepWords()
        let middle = lie.middle(here)
        loupe?.move(
            to: marking.point,
            withCaretRect: CGRect(x: middle.x, y: lie.y(here.row), width: 1, height: lie.cell.height), trackingCaret: true)
    }

    /// A program tells of no rows of its text but those that it shows: what the marked ones say is
    /// kept as they are seen, and one that is on its way is, once it is there.
    private func keepWords() {
        guard let terminal, let mark = terminal.selection, mark.text == .scrolled, let columns = program?.width else { return }
        for row in mark.first.row...mark.last.row where terminal.markedRows[row] == nil {
            terminal.markedRows[row] = cells(row, .scrolled).map { Array($0.prefix(columns)) }
        }
    }

    /// Only once a program's text went on it is known where that stands: it can have begun
    /// beside it, and nothing goes on there.
    private func standsBeside(_ program: ProgramScroll) {
        guard let marking, marking.text == .scrolled, let row = marking.began, let rows = program.rows,
            !rows.contains(row), let screen = terminal?.live
        else { return }
        let stands = Int(clamping: screen.first) + row
        self.marking = Marking(
            text: .printed, first: .init(row: stands, col: marking.first.col),
            last: .init(row: stands, col: marking.last.col), point: marking.point)
        program.letGo()
    }

    /// It is at an edge: the text goes on under it, and what is marked with that.
    private func goOn(_ depth: CGFloat, _ seconds: TimeInterval) {
        guard let terminal, let marking else { return pull.ended() }
        let rows = -EdgePull.pace(depth, least: 5, more: 25, most: 80) * CGFloat(seconds)
        guard marking.text == .printed else {
            program?.pull(rows)
            return tick()
        }
        if !terminal.pages.active {
            guard rows > 0 || terminal.showingHistory, terminal.beginPan() else { return }
        }
        way = rows > 0 ? -1 : 1
        move(rows * rowHeight, on: terminal, elapsed: seconds)
        extend()
    }

    private func lifted() {
        guard marking != nil else { return }
        marking = nil
        guard let terminal else { return }
        if terminal.selection?.text == .scrolled {
            program?.release(speed: 0)
            tick()
        } else if terminal.pages.active, panTicket == nil {
            terminal.finishPan()
        }
    }

    /// It was marked, or let go, by whoever did it.
    private func markChanged() {
        if marked == nil { markedIn = (program?.texts ?? 0, terminal?.live?.alternate == true) }
        marked = terminal?.selection
        if marked == nil { (marking, read) = (nil, nil) }
        if marked?.text != .scrolled, clock == nil, let program {
            // The program's own screen has stood there all along.
            memory = program.memory
            cancelGlide(settle: false)
        }
        showMark()
    }

    /// Lays what is marked over the rows, wherever they stand now.
    private func showMark() {
        guard let terminal, let mark = terminal.selection, let painter, let lie = lie(mark.text) else {
            return markView.clear()
        }
        if mark.text == .printed ? terminal.live?.alternate != markedIn.alternate : program?.texts != markedIn.texts {
            terminal.selection = nil
            return
        }
        markView.show(mark, lie, color: UIColor(rgb: painter.theme.cursor), scale: scale)
        guard mark.text == .scrolled, let program, let screen = terminal.live else { return }
        let place = Int(program.place.rounded())
        func cell(_ end: TerminalMark.Place) -> CellPoint? {
            (0..<Int(screen.rows)).contains(end.row + place)
                ? CellPoint(row: UInt16(end.row + place), col: UInt16(clamping: end.col)) : nil
        }
        terminal.markedCells = cell(mark.first).flatMap { first in cell(mark.last).map { (first, $0) } }
    }

    // MARK: The way to the end of a program's text

    /// Since when nothing says any more that there is more below.
    private var silent: CFTimeInterval?

    /// Whether the text of the program goes on below what it shows, and where in the view it
    /// ends: the way to its end stands there.
    private func lookBelow() {
        guard let terminal else { return }
        if let place = endOfText(terminal) {
            silent = nil
            if terminal.textGoesOn.map({ abs($0 - place) >= 1 }) ?? true { terminal.textGoesOn = place }
        } else if terminal.textGoesOn != nil, silent == nil {
            // It lays its words over the text anew a moment after that went on.
            let now = CACurrentMediaTime()
            silent = now
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self, weak terminal] in
                guard let self, let terminal, self.terminal === terminal, silent == now else { return }
                silent = nil
                if endOfText(terminal) == nil { terminal.textGoesOn = nil }
            }
        }
    }

    /// The rows above the screen of Claude Code are asked for before a finger wants them.
    private func lookAbove() {
        guard let terminal, terminal.live?.alternate == true, AgentName.program(terminal.facts) == "claude" else { return }
        above.look { [weak self] in
            guard let self, active, acceptsWheel, program == nil, let painter, let terminal = self.terminal,
                let screen = terminal.live, standsAtEnd(terminal, screen, painter)
            else { return nil }
            return (terminal, painter, screen)
        }
    }

    /// Whether what is above the screen of its program can be asked for: that shows it from where it
    /// stands, and stands where it stood only at the end of its text.
    private func standsAtEnd(_ terminal: Terminal, _ screen: Screen, _ painter: GridPainter) -> Bool {
        terminal.canType && !terminal.raw && !terminal.holds && !terminal.showingHistory && !terminal.asleep
            && screen.alternate && screen.tracksMouse && !screen.synchronized
            && AgentName.program(terminal.facts) == "claude" && painter.pointsDown(screen) == nil
    }

    /// The finger is about to go to older rows of that text: they are here, or on their way as
    /// soon as the computer has them.
    private func asksAbove(
        for scroll: ProgramScroll, _ terminal: Terminal, _ screen: Screen, _ painter: GridPainter, up: Bool
    ) {
        if let known = above.rows(of: terminal, painter, columns: screen.columns), scroll.learn(known),
            above.isWhole || !scroll.wantsAbove
        {
            return
        }
        // Where pictures stand on it, the screen that comes after is no more the same one.
        guard above.isAsking || up && scroll.wantsAbove && screen.frame.imageCount == 0,
            standsAtEnd(terminal, screen, painter)
        else { return }
        scroll.awaits(until: CACurrentMediaTime() + 0.25 + min(0.5, (terminal.host?.latency ?? 0) / 500))
        above.ask(terminal, painter, columns: screen.columns) { [weak scroll] in scroll?.learn($0) }
    }

    private func endOfText(_ terminal: Terminal) -> CGFloat? {
        guard terminal.canType, !terminal.holds, !terminal.showingHistory, let painter, let screen = terminal.live,
            screen.alternate, screen.tracksMouse, AgentName.program(terminal.facts) == "claude"
        else { return nil }
        // In the middle of a frame its rows are new ones above old ones.
        if program == nil, screen.synchronized { return terminal.textGoesOn }
        let row = program.map { $0.goesOn == true ? $0.rows.map { $0.upperBound - 1 } : nil } ?? painter.pointsDown(screen)
        guard let row, let lie = lie(.printed) else { return nil }
        return max(0, bounds.maxY - lie.y(lie.row + row + 1))
    }

    private var initialSize = 13.0
    @objc private func pinched(_ pinch: UIPinchGestureRecognizer) {
        guard active, window != nil else { return }
        if pinch.state == .began { initialSize = Preferences.shared.type.size }
        if pinch.state == .changed {
            Preferences.shared.type.size = max(8, min(28, (initialSize * pinch.scale).rounded()))
        }
    }

    private var rowHeight: CGFloat {
        guard let painter, let screen = terminal?.visible else { return 1 }
        let ratio = GridProjection(
            planes.front.area, cell: painter.cell, columns: screen.columns, rows: screen.rows
        ).ratio
        return max(1, painter.cell.height * ratio)
    }

    private func tick() {
        guard clock == nil else { return }
        pictures.wake()
        lastFrame = 0
        let display = CADisplayLink(target: ScrollClock(self), selector: #selector(ScrollClock.frame(_:)))
        let rate = Float(window?.windowScene?.screen.maximumFramesPerSecond ?? 60)
        display.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, rate), maximum: rate, preferred: rate)
        display.add(to: .main, forMode: .common)
        clock = display
    }

    /// Nothing moves. What is shown stays, for what is marked in it.
    private func rest() {
        clock?.invalidate()
        clock = nil
        pictures.rest()
    }

    private func cancelGlide(settle: Bool) {
        clock?.invalidate()
        clock = nil
        waiting = nil
        pictures.rest()
        if dragging { interrupted = true }
        if program != nil {
            program = nil
            terminal?.onFrame = nil
            // Its rows had their numbers from there.
            if terminal?.selection?.text == .scrolled { terminal?.selection = nil }
            // Remove the overlay in draw(_:) together with its replacement.
            // The UIView backing store can still contain the pre-drag grid.
            setNeedsDisplay()
        }
        dragging = false
        velocity = .init(speed: 0)
        owed = Owed()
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
            let isMarked = terminal.selection?.text == .scrolled
            guard active || marking != nil, program.valid(for: terminal, painter: painter, area: area),
                acceptsWheel || isMarked
            else {
                cancelGlide(settle: false)
                return
            }
            // Something else is in front: it stays as it is until that is gone.
            guard acceptsWheel else { return rest() }
            let goes = program.frame(terminal: terminal, dt: dt)
            if goes || isMarked && program.rests() {
                program.show(
                    on: self, surface: surface, pictures: pictures, scale: scale, caret: active,
                    until: CACurrentMediaTime() + Self.ahead)
                standsBeside(program)
                extend()
                keepWords()
                showMark()
                lookBelow()
                if !goes, marking == nil { rest() }
            } else {
                // Where another row came there meanwhile nothing is given to anybody.
                let waited = waiting.flatMap { program.isStill && abs(program.place - $0.place) < 0.01 ? $0 : nil }
                memory = program.memory
                cancelGlide(settle: false)
                lookBelow()
                if let waited { give(waited) }
            }
            return
        }
        guard panTicket == terminal.scrollGeneration, terminal.pages.active else {
            cancelGlide(settle: false)
            return
        }
        let pages = terminal.pages
        let coast = !dragging && abs(velocity.speed) > 20
        if coast { way = velocity.speed > 0 ? 1 : -1 }
        let travel = owed.pay(CGFloat(dt), least: 0.3) - (coast ? velocity.travel(seconds: dt) : 0)
        move(travel, on: terminal, elapsed: dt)
        if !dragging && !pages.waiting && owed.way == 0 && (pages.atEdge || !coast || pages.blocked) {
            cancelGlide(settle: true)
        }
    }

    /// The history goes with the finger. What that went before it was a drag is
    /// no leap: it is made good over a few frames.
    private func drag(_ points: CGFloat, on terminal: Terminal, speed: CGFloat) {
        guard points != 0 else { return }
        way = points > 0 ? -1 : 1
        let step = begins ? copysign(min(abs(points), abs(speed) / 60), points) : points
        begins = false
        owed.add(points - step)
        move(step, on: terminal)
    }

    @objc private func scrolled(_ pan: GridPan) {
        guard let terminal else { return }
        guard let screen = terminal.visible else { return }
        switch pan.state {
        case .began:
            if marking != nil {
                interrupted = true
                return
            }
            if !active { activate?() }
            planes.settle()
            terminal.reclaimSize()
            let point = hit(at: pan.contact ?? pan.location(in: self))
            pan.sendsWheel =
                !terminal.showingHistory && screen.routesPanToProgram(terminal.facts, direct: pan.contact != nil)
            let continuing =
                pan.sendsWheel && active && acceptsWheel && (!reduceMotion || terminal.selection?.text == .scrolled)
                && program?.valid(for: terminal, painter: painter, area: area) == true
            if !continuing { cancelGlide(settle: false) }
            interrupted = false
            if let contact = pan.contact {
                let p = pan.location(in: self)
                pan.setTranslation(CGPoint(x: p.x - contact.x, y: p.y - contact.y), in: self)
            }
            lastRow = 0
            if continuing {
                if let point { program?.resume(at: point) }
                dragging = true
                tick()
            } else if pan.sendsWheel, !planes.waits, let painter, let point,
                let scroll = ProgramScroll(
                    terminal, grid: screen, hit: point, painter: painter, area: area, rowHeight: rowHeight,
                    memory: memory)
            {
                scrolls(scroll, terminal)
                asksAbove(for: scroll, terminal, screen, painter, up: pan.velocity(in: self).y > 0)
                // What is marked beside that text stands still, and nothing else does.
                if let mark = terminal.selection, let rows = scroll.rows {
                    let top = Int(clamping: screen.first)
                    if rows.overlaps(mark.first.row - top..<mark.last.row - top + 1) { terminal.selection = nil }
                } else {
                    terminal.selection = nil
                }
                dragging = true
                tick()
            } else if !pan.sendsWheel && !screen.alternate && terminal.beginPan() {
                panTicket = terminal.scrollGeneration
                dragging = true
                begins = true
                tick()
            }
            fallthrough
        case .changed:
            guard !interrupted else { return }
            let translation = pan.translation(in: self).y
            let dy = translation - lastRow
            if let program {
                lastRow = translation
                guard acceptsWheel, program.valid(for: terminal, painter: painter, area: area) else {
                    cancelGlide(settle: false)
                    return
                }
                program.move(dy, speed: pan.velocity(in: self).y)
            } else if let panTicket {
                guard terminal.scrollGeneration == panTicket && terminal.pages.active else { return }
                lastRow = translation
                drag(dy, on: terminal, speed: pan.velocity(in: self).y)
            } else {
                let n = Int(dy / rowHeight)
                guard n != 0 else { return }
                lastRow += CGFloat(n) * rowHeight
                if pan.sendsWheel {
                    guard acceptsWheel, screen.tracksMouse, !terminal.showingHistory,
                        let hit = hit(at: pan.location(in: self))
                    else { return }
                    if terminal.selection != nil { terminal.selection = nil }
                    terminal.sendWheel(n, on: screen, at: hit)
                } else if screen.alternate || screen.first > 0 || terminal.showingHistory {
                    guard !screen.alternate || !screen.tracksMouse else { return }
                    terminal.scroll(lines: -n)
                }
            }
        case .ended:
            let final = pan.translation(in: self).y - lastRow
            if let program {
                guard acceptsWheel, program.valid(for: terminal, painter: painter, area: area) else {
                    cancelGlide(settle: false)
                    return
                }
                program.move(final, speed: pan.velocity(in: self).y)
                dragging = false
                let speed = pan.rested ? 0 : pan.velocity(in: self).y
                program.release(speed: speed, reduceMotion: reduceMotion)
                return
            }
            guard dragging, panTicket == terminal.scrollGeneration else { return }
            drag(final, on: terminal, speed: pan.velocity(in: self).y)
            dragging = false
            var speed = pan.rested ? 0 : -pan.velocity(in: self).y
            // Lifted slowly, it was not meant to go on.
            if abs(speed) < 130 { speed = 0 }
            if let caught, speed * caught.speed > 0, CACurrentMediaTime() - caught.time < 0.4 {
                speed += caught.speed * 0.8
            }
            caught = nil
            velocity = ScrollVelocity(
                speed: reduceMotion ? 0 : speed,
                rate: UIScrollView.DecelerationRate.normal.rawValue)
            lastFrame = 0
            if reduceMotion {
                move(owed.way, on: terminal)
                cancelGlide(settle: true)
            }
        case .cancelled, .failed: cancelGlide(settle: true)
        default: break
        }
    }
}

extension UIView {
    /// The controller over all others in this view's window.
    private var topmost: UIViewController? {
        var top = window?.rootViewController
        while let next = top?.presentedViewController { top = next }
        return top
    }

    /// The system asks something over the window. The keyboard is only lent
    /// to that: nobody put it away, and the system gives it back by itself.
    var isAsked: Bool { (topmost as? UIAlertController)?.isBeingDismissed == false }

    /// Nothing stands over the page this is on, or is still on its way out.
    var isUncovered: Bool {
        guard let top = topmost?.viewIfLoaded else { return false }
        return isDescendant(of: top)
    }
}
