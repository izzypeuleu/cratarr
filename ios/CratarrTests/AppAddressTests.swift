import XCTest

@testable import Cratarr

/// P2.6 — the pure launch resolver. Both inputs are parameters, so no `UserDefaults` or bundle is
/// touched. House rules for this target (see PrefsTests.swift): never `throw` from a test body and
/// never `XCTUnwrap` — a thrown error here hangs CoreSymbolication for 10+ minutes — so every
/// failure path is `guard ... else { print; XCTFail; return }`.
final class AppAddressTests: XCTestCase {

    private func fail(_ what: String) {
        print("AppAddressTests FAIL: \(what)")
        XCTFail(what)
    }

    /// Order rule a: what the owner stored wins, even over the build setting.
    func testStoredAddressBeatsTheBuildSetting() {
        let got = AppAddress.resolve(
            stored: "https://cratarr.example",
            buildSetting: "http://127.0.0.1:8082")
        guard got == .use("https://cratarr.example") else {
            fail("stored should win: \(got)")
            return
        }
    }

    /// Order rule b: with nothing stored, the build setting keeps existing developer builds working.
    func testBuildSettingUsedWhenNothingStored() {
        let got = AppAddress.resolve(stored: nil, buildSetting: "http://127.0.0.1:8082")
        guard got == .use("http://127.0.0.1:8082") else {
            fail("build setting should be used: \(got)")
            return
        }
    }

    /// An empty or whitespace-only stored value is not an address; it must fall through.
    func testWhitespaceStoredValueFallsThroughToTheBuildSetting() {
        let got = AppAddress.resolve(stored: "   ", buildSetting: "https://cratarr.example")
        guard got == .use("https://cratarr.example") else {
            fail("whitespace stored should fall through: \(got)")
            return
        }
        let empty = AppAddress.resolve(stored: "", buildSetting: "https://cratarr.example")
        guard empty == .use("https://cratarr.example") else {
            fail("empty stored should fall through: \(empty)")
            return
        }
    }

    /// Order rule c: neither present asks the user.
    func testNeitherPresentAsksTheUser() {
        let got = AppAddress.resolve(stored: nil, buildSetting: nil)
        guard got == .askUser else {
            fail("nothing anywhere should ask the user: \(got)")
            return
        }
    }

    /// The unset build setting survives as the literal "$(CRATARR_SERVER_URL)"; `ServerAddress`
    /// already rejects it, and the resolver must not let it count as configured.
    func testUnexpandedBuildSettingPlaceholderAsksTheUser() {
        let got = AppAddress.resolve(stored: nil, buildSetting: "$(CRATARR_SERVER_URL)")
        guard got == .askUser else {
            fail("the placeholder should not count as an address: \(got)")
            return
        }
    }

    /// A stored value that is present but is not an address must fall through, not win.
    func testAnInvalidStoredValueFallsThroughToTheBuildSetting() {
        let got = AppAddress.resolve(stored: "not-a-url", buildSetting: "https://cratarr.example")
        guard got == .use("https://cratarr.example") else {
            fail("an unusable stored value should fall through: \(got)")
            return
        }
    }

    /// What the resolver hands on is the normalised address, so nothing downstream has to trim it.
    func testAStoredAddressIsHandedOnTrimmed() {
        let got = AppAddress.resolve(stored: "  https://cratarr.example\n", buildSetting: nil)
        guard got == .use("https://cratarr.example") else {
            fail("a stored address should come back trimmed: \(got)")
            return
        }
    }

}
