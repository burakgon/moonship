import UIKit

extension UIResponder {
    private static weak var found: UIResponder?

    /// What the keys go to now.
    static var first: UIResponder? {
        found = nil
        UIApplication.shared.sendAction(#selector(isTheFirst), to: nil, from: nil, for: nil)
        return found
    }

    @objc private func isTheFirst() { Self.found = self }
}
