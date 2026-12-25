import AppKit
import SwiftUI

/// Keep Close Window local to the pairing window even when the active
/// terminal has installed its own Close command in the main menu.
final class DirectPanel: NSWindow {
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if event.type == .keyDown,
            event.modifierFlags.intersection([.command, .option, .control, .shift]) == [.command],
            event.charactersIgnoringModifiers?.lowercased() == "w"
        {
            if !event.isARepeat { performClose(nil) }
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
}

/// This object lives in Moonship's ordinary AppKit process. It neither
/// installs an application delegate nor owns an event loop or status item.
@MainActor
final class IntegratedDirect: NSObject, NSWindowDelegate {
    private let console: HostConsole
    private let interface: DirectInterface
    private var window: NSWindow?
    private static var shared: IntegratedDirect?
    private var waitingForNetwork: Task<Void, Never>?

    init(store: HostStore, installation: Data) {
        console = HostConsole(store: store, installation: installation)
        interface = DirectInterface(console)
        super.init()
        console.launch()
    }

    static func perform(_ action: Int32, installation: Data) -> Int32 {
        if action == 0 {
            guard shared == nil, installation.count == 16 else { return 0 }
            shared = IntegratedDirect(store: .standard, installation: installation)
            return 1
        }
        guard let shared else { return 0 }
        switch action {
        case 1, 2: shared.open(pairing: action == 2)
        case 3:
            shared.console.shutdown()
            self.shared = nil
        default: return 0
        }
        return 1
    }

    /// What Moonship's window asks (`DirectInterface`): none where Direct was
    /// never begun.
    static func ask(_ said: Data) -> Data? { shared?.interface.answer(said) }

    private func open(pairing: Bool) {
        if window == nil {
            let view = NSHostingView(rootView: DirectWindow(console: console))
            view.sizingOptions = [.minSize]
            let panel = DirectPanel(
                contentRect: NSRect(x: 0, y: 0, width: 522, height: 650),
                styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
            panel.title = "Moonship Direct"
            panel.contentView = view
            panel.minSize = NSSize(width: 450, height: 502)
            panel.isReleasedWhenClosed = false
            panel.isRestorable = false
            panel.delegate = self
            panel.center()
            window = panel
        }
        waitingForNetwork?.cancel()
        if pairing, console.running, console.pairing == nil {
            if !console.networks.isEmpty {
                console.beginPairing()
            } else {
                waitingForNetwork = Task { [weak self] in
                    for _ in 0..<30 {
                        do { try await Task.sleep(for: .milliseconds(100)) } catch { return }
                        guard let self, console.running, console.pairing == nil else { return }
                        if !console.networks.isEmpty {
                            console.beginPairing()
                            return
                        }
                    }
                }
            }
        }
        NSApp.activate()
        window?.makeKeyAndOrderFront(nil)
    }

    func windowWillClose(_ notification: Notification) {
        waitingForNetwork?.cancel()
        console.endPairing()
        console.discardEdits()
    }
}

// All actions are called by Moonship on its AppKit thread. The 16-byte
// installation identifier is public and is copied synchronously.
@_cdecl("moonship_direct_v1")
public func moonshipDirect(_ action: Int32, _ bytes: UnsafePointer<UInt8>?) -> Int32 {
    guard Thread.isMainThread else { return 0 }
    let installation = bytes.map { Data(bytes: $0, count: 16) } ?? Data()
    return MainActor.assumeIsolated { IntegratedDirect.perform(action, installation: installation) }
}
