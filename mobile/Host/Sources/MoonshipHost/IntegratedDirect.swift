import Foundation

/// Direct inside Moonship's own process. It has no window and no words: both
/// are Moonship's, which asks for what they show (`DirectInterface`).
@MainActor
final class IntegratedDirect {
    private let console: HostConsole
    private let interface: DirectInterface
    private static var shared: IntegratedDirect?

    init(store: HostStore, installation: Data) {
        console = HostConsole(store: store, installation: installation)
        interface = DirectInterface(console)
        console.launch()
    }

    /// 0 begins it, once in a process, and 3 ends it.
    static func perform(_ action: Int32, installation: Data) -> Int32 {
        switch action {
        case 0:
            guard shared == nil, installation.count == 16 else { return 0 }
            shared = IntegratedDirect(store: .standard, installation: installation)
        case 3:
            guard let running = shared else { return 0 }
            running.console.shutdown()
            shared = nil
        default: return 0
        }
        return 1
    }

    /// What Moonship's window asks (`DirectInterface`): none where Direct was
    /// never begun.
    static func ask(_ said: Data) -> Data? { shared?.interface.answer(said) }
}

// All actions are called by Moonship on its AppKit thread. The 16-byte
// installation identifier is public and is copied synchronously.
@_cdecl("moonship_direct_v1")
public func moonshipDirect(_ action: Int32, _ bytes: UnsafePointer<UInt8>?) -> Int32 {
    guard Thread.isMainThread else { return 0 }
    let installation = bytes.map { Data(bytes: $0, count: 16) } ?? Data()
    return MainActor.assumeIsolated { IntegratedDirect.perform(action, installation: installation) }
}
