import SwiftUI

extension View {
    /// The identifier the tests find a control by, where its caller gave one.
    @ViewBuilder func identified(_ id: String?) -> some View {
        if let id { accessibilityIdentifier(id) } else { self }
    }
}
