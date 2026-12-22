import MoonshipLink
import SwiftUI

/// The row at the viewer's foot while this device controls the Mac: how a
/// finger moves the pointer, the Mac's keys, the keyboard, and last the stop.
/// The field for the Mac's text stands over it. It reads nothing of the
/// picture's measurements, so a menu open here stays open as they change.
struct LiveControls: View {
    @Bindable var model: LiveScreensModel
    var focused: FocusState<Bool>.Binding
    /// A pad is there now, chosen or by the posture.
    let pad: Bool
    /// On its side, a phone's keyboard leaves room for these two rows and no more.
    let low: Bool

    private var playback: LivePlayback { model.playback }

    var body: some View {
        VStack(spacing: low ? 4 : Measure.gap) {
            if model.typing { field }
            // As high as the button it takes the place of, so the picture
            // above it stays where it is.
            HStack(spacing: 0) {
                pointer
                Spacer(minLength: Measure.gap)
                HStack(spacing: Measure.gap) {
                    keys
                    keyboard
                    stop
                }
            }
            .frame(height: low ? Measure.target : 48)
        }
        .padding(.horizontal, Measure.edge).padding(.top, low ? 0 : 6)
        .padding(.bottom, low ? 4 : focused.wrappedValue ? Measure.gap : -9)
    }

    // MARK: The pointer

    private var pointer: some View {
        Menu {
            Picker("Pointer", selection: Binding(get: { pad }, set: choosePad)) {
                Label("Direct Touch", systemImage: "hand.tap").tag(false)
                Label("Trackpad", systemImage: "rectangle.and.hand.point.up.left").tag(true)
            }
            if pad {
                Button("Center Pointer", systemImage: "dot.scope", action: model.centerPointer)
                    .accessibilityIdentifier("live-pad-center")
            } else {
                Picker("One Finger", selection: $model.drags) {
                    Label("Scrolls", systemImage: "arrow.up.and.down").tag(false)
                    Label("Drags", systemImage: "hand.draw").tag(true)
                }
            }
        } label: {
            // Where the row is narrow the sign alone says it.
            ViewThatFits(in: .horizontal) {
                pointerLabel(named: true)
                pointerLabel(named: false)
            }
            .frame(height: Measure.target)
            .contentShape(.capsule)
            .glassEffect(.regular.interactive(), in: .capsule)
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .layoutPriority(1)
        .accessibilityLabel("Pointer")
        .accessibilityValue(pad ? Text("Trackpad") : model.drags ? Text("Drags") : Text("Touch"))
        .accessibilityIdentifier("live-toggle-pad")
    }

    private func pointerLabel(named: Bool) -> some View {
        HStack(spacing: 6) {
            Image(systemName: pad ? "rectangle.and.hand.point.up.left" : model.drags ? "hand.draw" : "hand.tap")
            if named { Text(pad ? "Trackpad" : "Touch").font(.subheadline.weight(.medium)).fixedSize() }
            Image(systemName: "chevron.down").font(.caption2.weight(.bold)).foregroundStyle(.secondary)
        }
        .padding(.horizontal, 14)
    }

    /// The pad takes the keyboard's place, and the keyboard the pad's.
    private func choosePad(_ wanted: Bool) {
        guard wanted != pad else { return }
        if wanted {
            focused.wrappedValue = false
            model.typing = false
        }
        model.drags = false
        model.pointer.cancel()
        model.pad = wanted
    }

    // MARK: The keys

    private var keys: some View {
        GlassCircleMenu("Mac Keys", systemImage: "command") {
            Section {
                key("Return", "return", .enter)
                key("Escape", "escape", .escape)
                key("Tab", "arrow.right.to.line", .tab)
                // Pressed several times in a row, as the arrows are.
                key("Delete", "delete.left", .delete).menuActionDismissBehavior(.disabled)
            }
            Section {
                key("Select All", "character.textbox", .selectAll)
                key("Copy", "doc.on.doc", .copy)
                key("Paste on Mac", "doc.on.clipboard", .paste)
                key("Undo", "arrow.uturn.backward", .undo)
            }
            // The four arrows are one row of four, as a keyboard has them.
            ControlGroup {
                key("Left", "arrow.left", .left)
                key("Down", "arrow.down", .down)
                key("Up", "arrow.up", .up)
                key("Right", "arrow.right", .right)
            }
            .controlGroupStyle(.compactMenu)
            .menuActionDismissBehavior(.disabled)
        }
        .accessibilityIdentifier("live-keys")
    }

    private func key(_ name: LocalizedStringKey, _ symbol: String, _ key: ControlPacket.Key) -> some View {
        Button(name, systemImage: symbol) { model.press(key) }
    }

    // MARK: The keyboard

    private var keyboard: some View {
        GlassCircle(
            focused.wrappedValue ? "Hide Keyboard" : "Keyboard",
            systemImage: focused.wrappedValue ? "keyboard.chevron.compact.down" : "keyboard"
        ) {
            if focused.wrappedValue {
                focused.wrappedValue = false
                model.typing = false
            } else {
                model.typing = true
                focused.wrappedValue = true
            }
        }
        .accessibilityIdentifier("live-keyboard")
    }

    private var field: some View {
        SendField(
            prompt: Text("Text for the Mac"), text: $model.draft, selection: .constant(nil), focused: focused,
            symbol: "arrow.up", name: Text("Send"), busy: playback.writing, takesBlanks: true,
            lines: low ? 1...1 : 1...5, fieldID: "live-input", confirmID: "live-send", confirm: model.write
        )
        .literalInput()
        .onAppear { focused.wrappedValue = true }
    }

    // MARK: The stop

    private var stop: some View {
        Button(action: model.releaseControl) {
            Image(systemName: "stop.fill").font(.subheadline.weight(.bold)).foregroundStyle(.black)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .frame(width: 34, height: 34).background(.white, in: .circle)
                .frame(width: Measure.target, height: Measure.target).contentShape(.circle)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Stop Control")
        .accessibilityIdentifier("live-release")
    }
}

/// How control ended, or why it was not given, on a plane over the foot. It
/// stays until it is put away or control is taken again: a press that was not
/// confirmed must not be missed.
struct LiveNoticeLine: View {
    let notice: LivePlayback.ControlNotice
    let dismiss: () -> Void

    var body: some View {
        NetLine(
            .failed, text: Text(verbatim: words), textID: "live-notice", actionTitle: Text("Dismiss"),
            actionID: "live-notice-dismiss", action: dismiss
        )
        .frame(maxWidth: 480).frame(maxWidth: .infinity)
        .padding(.horizontal, Measure.edge)
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
        .onAppear { AccessibilityNotification.Announcement(words).post() }
    }

    private var words: String {
        switch notice {
        case .stopped: String(localized: "Control ended with the picture.")
        case .unconfirmed: String(localized: "Your last input wasn’t confirmed. Check the Mac before you repeat it.")
        case .window: String(localized: "Control ended. The window must be open and in front on the Mac.")
        case .reshaped: String(localized: "The window changed size. Take control again.")
        case .refused: String(localized: "The Mac did not give control. Try again.")
        case .taken: String(localized: "Another device took control.")
        }
    }
}
