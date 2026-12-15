import Foundation
import Testing

@testable import Moonship

struct ReleasePreviewTests {
    @Test func releaseHasANumericVersionAndLiteralChanges() throws {
        let data = Data(
            """
            ## 0.15.5 · 2026-12-15

            ### What’s new

            - [Review](https://example.com) in **Projects**
            - Önizle
            """.utf8)
        let preview = try ReleasePreview(data, version: "0.15.5")
        #expect(preview.version == "0.15.5")
        #expect(preview.date == "2026-12-15")
        #expect(
            preview.entries == [
                .heading("What’s new"), .change("[Review](https://example.com) in **Projects**"), .change("Önizle"),
            ])
    }

    @Test func thePublishedFormatIsBoundedAndContainsOnlyReadableText() {
        let header = "## 0.15.5 · 2026-12-15\n"
        let invalid = [
            "## 0.15.4 · 2026-12-15\n- Older",
            "## 0.15.5 · 2026-02-30\n- Future",
            header + "### Empty", header + "### \n- Empty title", header + "-  ",
            header + "- null\0", header + "- misleading\u{202E}text", header + "- cell\tcell",
            header + "- text\n<script>bad()</script>", header + "- " + String(repeating: "ü", count: 384),
            header + String(repeating: "- ok\n", count: 97),
            header + "- hi\n" + String(repeating: "\n", count: 32_768),
        ]
        for sample in invalid {
            #expect(throws: URLError.self) {
                try ReleasePreview(Data(sample.utf8), version: "0.15.5")
            }
        }
        #expect(throws: URLError.self) {
            try ReleasePreview(Data((header + "- text").utf8) + Data([0xff]), version: "0.15.5")
        }
    }

    @Test func followsOnlyThisProjectsTaggedReleaseAndItsOwnAsset() throws {
        let tagged = "https://github.com/burakgon/moonship/releases/download/v0.15.5/release-notes.md"
        let asset =
            "https://release-assets.githubusercontent.com/github-production-release-asset/1489206358/abc-123?sig=test"
        let tagURL = try #require(URL(string: tagged))
        let assetURL = try #require(URL(string: asset))
        let tag = try #require(ReleaseRoute.latest.next(tagURL))
        #expect(tag == .tag("0.15.5"))
        let file = try #require(tag.next(assetURL))
        #expect(file == .asset("0.15.5"))
        #expect(file.next(assetURL) == nil)
        for value in [
            asset, tagged + "?token=1", tagged + "#other",
            tagged.replacing("https:", with: "http:"),
            tagged.replacing("github.com", with: "github.com.evil"),
            tagged.replacing("github.com", with: "username@github.com"),
            tagged.replacing("moonship", with: "other"),
            tagged.replacing("0.15.5", with: "0.15.5-beta"),
            tagged.replacing("0.15.5", with: "0.15.012"),
            tagged.replacing("0.15.5", with: "0.15.55555555555555"),
        ] {
            let url = try #require(URL(string: value))
            #expect(ReleaseRoute.latest.next(url) == nil)
        }
        for value in [
            tagged, asset.replacing("1489206358", with: "42"),
            asset.replacing("abc-123", with: "%2E%2E/other"),
            asset.replacing("https:", with: "http:"),
        ] {
            let url = try #require(URL(string: value))
            #expect(tag.next(url) == nil)
        }
    }

    @Test func previewIsAnAnonymousShortLivedRequest() {
        let config = ReleasePreview.configuration()
        #expect(config.urlCache == nil)
        #expect(config.urlCredentialStorage == nil)
        #expect(config.httpCookieStorage == nil)
        #expect(!config.httpShouldSetCookies)
        #expect(config.timeoutIntervalForResource == 12)
        #expect(config.requestCachePolicy == .reloadIgnoringLocalCacheData)
        #expect(!config.waitsForConnectivity)
    }
}
