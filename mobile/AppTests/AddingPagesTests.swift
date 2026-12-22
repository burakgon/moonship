import SwiftUI
import XCTest

@testable import Moonship

/// The steps of adding a computer at the largest text.
@MainActor
final class AddingPagesTests: XCTestCase {
    /// The step with the code is as wide as the screen, however long the words
    /// of its buttons are: its field stands where it stands at any size.
    func testTheStepWithACodeKeepsItsMarginsAtTheLargestText() async throws {
        var edges = [CGFloat]()
        for size in [DynamicTypeSize.large, .accessibility5] {
            let stage = try await Stage()
            defer { stage.close() }
            stage.show(CodeStep().dynamicTypeSize(size))
            try await stage.until("There is no field for a code") { stage.area("")?.window != nil }
            try await stage.sheet()
            let field = try XCTUnwrap(stage.area(""))
            edges.append(field.convert(field.bounds, to: nil).minX)
        }
        XCTAssertEqual(edges[1], edges[0], accuracy: 1)
    }
}
