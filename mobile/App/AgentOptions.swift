import SwiftUI

struct ModelSelection: Equatable {
    var id = ""
    var effort = ""

    func validated(with choices: [ModelChoice]) -> Self {
        guard let model = choices.first(where: { $0.id == id }) else { return Self() }
        return Self(id: model.id, effort: model.efforts.contains(effort) ? effort : "")
    }
}
