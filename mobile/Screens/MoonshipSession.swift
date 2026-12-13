#if os(iOS)
    import OpenScreensCore
    import SwiftUI

    /// Export the iPhone/iPad session chrome, including its hinge-aware
    /// trackpad, without the separate OpenScreens app and library scenes.
    public struct MoonshipSession: View {
        let model: AppModel
        let session: RemoteSession
        let onClose: () -> Void

        public init(model: AppModel, session: RemoteSession, onClose: @escaping () -> Void) {
            self.model = model
            self.session = session
            self.onClose = onClose
        }

        public var body: some View {
            SessionScreen(session: session, onClose: onClose)
                .environment(model)
        }
    }
#endif
