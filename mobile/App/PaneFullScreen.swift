import MoonshipBridge
import SwiftUI

enum PaneSpace {
    /// A wide but short phone in landscape still presents one terminal.
    /// Measure the window without the keyboard or a temporary sidebar.
    static func permitsSplit(_ size: CGSize) -> Bool {
        size.width >= 600 && size.height >= 500
    }

    /// The list beside the work: width decides, not the device. From 700
    /// points of width two columns (a Duo's inner screen held wide, a
    /// tablet), one below (its cover, the inner screen held upright), and
    /// one where the window is too low for a list (a phone on its side).
    /// The window's own size, without the keyboard.
    static func twoColumns(_ size: CGSize) -> Bool { size.width >= 700 && size.height >= 500 }

    /// A short screen keeps its height for the work: a Duo's cover and its
    /// open inner screen, a small phone.
    static func short(_ size: CGSize) -> Bool { size.height < 720 }
}

struct PaneFullScreenButton: View {
    let terminal: Terminal
    let host: Computer
    var body: some View {
        Button("Full screen", systemImage: "arrow.up.left.and.arrow.down.right") {
            host.toggleFullScreen(terminal.id)
        }
        .labelStyle(.iconOnly)
        .accessibilityIdentifier("pane-fullscreen-\(terminal.id)")
        .accessibilityValue(Text(verbatim: terminal.facts.displayName))
        .help("Full screen")
    }
}

struct ExitTerminalFullScreen: View {
    let host: Computer
    let terminal: Terminal
    var body: some View {
        FloatingControls {
            Button("Exit full screen", systemImage: "arrow.down.right.and.arrow.up.left") {
                host.toggleFullScreen(terminal.id)
            }.labelStyle(.iconOnly).foregroundStyle(.white).buttonStyle(IconAction())
                .background(.black.opacity(0.72), in: .circle)
                .overlay(Circle().strokeBorder(.white.opacity(0.23)).allowsHitTesting(false))
                .accessibilityIdentifier("pane-restore")
                .accessibilityValue(Text(verbatim: terminal.facts.displayName))
        }
    }
}
