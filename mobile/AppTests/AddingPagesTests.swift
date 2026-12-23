import MoonshipLink
import SwiftUI
import XCTest

@testable import Moonship

/// The steps of adding a computer at the largest text.
@MainActor
final class AddingPagesTests: XCTestCase {
    private func first<Kind: UIView>(_ kind: Kind.Type, in view: UIView?) -> Kind? {
        if let found = view as? Kind { return found }
        for inner in view?.subviews ?? [] { if let found = first(kind, in: inner) { return found } }
        return nil
    }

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

    /// Why a computer did not answer is longer than the screen, and is read
    /// from its first line, though the page was short while it was reached.
    func testWhyNothingAnsweredBeginsAtItsFirstLineAtTheLargestText() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let adding = stage.fleet.adding
        adding.begin(.code)
        adding.pair = { _, _ in
            try await Task.sleep(for: .seconds(1))
            throw LinkFailure.timeout
        }
        adding.read(try Adding.sample(ssh: false), from: .text)
        adding.agree(in: stage.fleet)
        stage.show(ConfirmStep().dynamicTypeSize(.accessibility5))
        try await stage.until("It answered") { if case .failed = adding.joining { true } else { false } }
        try await Task.sleep(for: .seconds(1))
        let page = try XCTUnwrap(first(UIScrollView.self, in: stage.over?.view))
        let room = page.bounds.inset(by: page.adjustedContentInset).height
        XCTAssertGreaterThan(page.contentSize.height, room, "There is nothing to scroll")
        XCTAssertEqual(page.contentOffset.y, -page.adjustedContentInset.top, accuracy: 1)
    }
}
