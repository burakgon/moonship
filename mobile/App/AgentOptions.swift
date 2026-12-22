import SwiftUI

struct ModelSelection: Codable, Equatable {
    var id = ""
    var effort = ""

    func validated(with choices: [ModelChoice]) -> Self {
        guard let model = choices.first(where: { $0.id == id }) else { return Self() }
        return Self(id: model.id, effort: model.efforts.contains(effort) ? effort : "")
    }

    /// Antigravity names each level of a model as a model of its own, so
    /// one level is always said: its effort has no Default.
    static func offersDefaultEffort(_ agent: String) -> Bool { agent != "agy" }

    /// The model `id` chosen after this one: the effort chosen stays where
    /// that model has it; for Antigravity else the model's own level, or
    /// its first (`app/new_tab.rs`).
    func choosing(_ id: String, in choices: [ModelChoice], agent: String) -> Self {
        guard let model = choices.first(where: { $0.id == id }) else { return Self(id: id) }
        var next = Self(id: id, effort: effort).validated(with: choices)
        if !Self.offersDefaultEffort(agent), next.effort.isEmpty, let first = model.efforts.first {
            next.effort = model.efforts.contains(model.standard) ? model.standard : first
        }
        return next
    }
}
