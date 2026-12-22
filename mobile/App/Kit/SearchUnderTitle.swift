import SwiftUI

extension View {
    /// Keeps the page's search field under its title, where `searchable` was
    /// asked to put it. A field that comes later than its page, with the list
    /// it searches, is put at the foot by the system otherwise. It belongs on
    /// what is there from the first, not on the list.
    func searchUnderTitle() -> some View { background { Keeper().frame(width: 0, height: 0) } }
}

private struct Keeper: UIViewRepresentable {
    func makeUIView(context: Context) -> Probe { Probe() }
    func updateUIView(_ probe: Probe, context: Context) {}

    final class Probe: UIView {
        override init(frame: CGRect) {
            super.init(frame: frame)
            isHidden = true
            isUserInteractionEnabled = false
        }

        required init?(coder: NSCoder) { nil }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard window != nil else { return }
            var next: UIResponder? = self
            while let responder = next, !(responder is UINavigationController) {
                if let page = responder as? UIViewController {
                    page.navigationItem.searchBarPlacementAllowsToolbarIntegration = false
                }
                next = responder.next
            }
        }
    }
}
