import MoonshipBridge
import SwiftUI

/// The panes of the tab in front. Both the keyboard and the Duo hinge change
/// the available geometry: the grid stays in one stable SwiftUI slot.
struct Workspace: View {
    let node: Pane
    let host: Computer
    @Environment(Fleet.self) private var fleet

    var body: some View {
        GeometryReader { proxy in
            let size = proxy.size
            let divided = DisplayDivision.active(in: proxy, minimum: PaneFrames.minimum) != nil
            let several = node.ids.count > 1
            // Panes with no keys under them go down into the room the system
            // keeps at the screen's edge, so far that a chat's field in one
            // stands where it stands alone.
            let deeper =
                several ? Measure.gap - Measure.foot(below: proxy.safeAreaInsets.bottom, column: fleet.sideBar) : 0
            PaneGroup(node: node, host: host, multiple: several)
                .padding(.horizontal, several ? 5 : 0)
                .frame(width: max(1, size.width), height: max(1, size.height + deeper))
                .clipShape(PaneEdge(open: true))
                .frame(width: size.width, height: size.height, alignment: .topLeading)
                .onChange(of: divided, initial: true) { _, fixed in host.fixedDivision = fixed }
                .onDisappear { host.fixedDivision = false }
        }
    }
}
