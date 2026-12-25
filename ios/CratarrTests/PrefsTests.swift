import XCTest

@testable import Cratarr

/// P2.6 — the two-address store and the safe-default chooser.
///
/// House rules for this target (learned the hard way, see BridgeTests.swift): never `throw` from
/// a test body and never `XCTUnwrap` — a thrown error here hangs CoreSymbolication for 10+
/// minutes — so every failure path is `guard ... else { print; XCTFail; return }`.
final class PrefsTests: XCTestCase {

    private var suiteName: String!
    private var defaults: UserDefaults!

    override func setUp() {
        super.setUp()
        suiteName = "app.cratarr.ios.tests.prefs." + UUID().uuidString
        defaults = UserDefaults(suiteName: suiteName)
        Prefs.useDefaults(defaults)
    }

    override func tearDown() {
        Prefs.useDefaults(.standard)
        if let suiteName { defaults.removePersistentDomain(forName: suiteName) }
        defaults = nil
        suiteName = nil
        super.tearDown()
    }

    private func fail(_ what: String) {
        print("PrefsTests FAIL: \(what)")
        XCTFail(what)
    }

    // MARK: - a) round trip

    func testRoundTripSurvivesAFreshInstanceOverTheSameSuite() {
        if (try? Prefs.setAddress("https://cratarr.example", key: Prefs.publicAddressKey)) == nil {
            fail("the public address was refused")
            return
        }
        if (try? Prefs.setAddress("http://cratarr.home:8082", key: Prefs.localAddressKey)) == nil {
            fail("the local address was refused")
            return
        }
        Prefs.preferLocal = true
        Prefs.playerName = "Test Player"
        Prefs.localVerified = true

        // A fresh instance reading the same suite must see every field.
        let fresh = UserDefaults(suiteName: suiteName)
        guard let fresh else {
            fail("could not reopen the suite")
            return
        }
        Prefs.useDefaults(fresh)
        guard Prefs.publicAddress == "https://cratarr.example" else {
            fail("publicAddress did not survive: \(String(describing: Prefs.publicAddress))")
            return
        }
        guard Prefs.localAddress == "http://cratarr.home:8082" else {
            fail("localAddress did not survive: \(String(describing: Prefs.localAddress))")
            return
        }
        guard Prefs.preferLocal == true else {
            fail("preferLocal did not survive")
            return
        }
        guard Prefs.playerName == "Test Player" else {
            fail("playerName did not survive")
            return
        }
        guard Prefs.localVerified == true else {
            fail("localVerified did not survive")
            return
        }
        guard Prefs.preferredAddress(preferLocal: true) == "http://cratarr.home:8082" else {
            fail("chooser should return the local address in the verified round-trip state")
            return
        }
    }

    // MARK: - b) invalid addresses are refused, not stored

    func testInvalidAddressesAreRefusedAndDoNotOverwriteAGoodValue() {
        guard (try? Prefs.setAddress("https://cratarr.example", key: Prefs.publicAddressKey)) != nil else {
            fail("the good address was refused")
            return
        }
        for bad in ["foo", "ftp://x", ""] {
            let set = try? Prefs.setAddress(bad, key: Prefs.publicAddressKey)
            guard set == nil else {
                fail("\"\(bad)\" should have thrown InvalidAddressError")
                return
            }
            guard Prefs.publicAddress == "https://cratarr.example" else {
                fail("\"\(bad)\" overwrote the stored address: \(String(describing: Prefs.publicAddress))")
                return
            }
        }
        // The same rule applies to the local address.
        guard (try? Prefs.setAddress("foo", key: Prefs.localAddressKey)) == nil,
              Prefs.localAddress == nil else {
            fail("an invalid local address was stored: \(String(describing: Prefs.localAddress))")
            return
        }
    }

    // MARK: - c) unverified local never wins, even with preferLocal

    func testChooserReturnsPublicWhenLocalIsNotVerified() {
        guard (try? Prefs.setAddress("https://cratarr.example", key: Prefs.publicAddressKey)) != nil,
              (try? Prefs.setAddress("http://cratarr.home:8082", key: Prefs.localAddressKey)) != nil else {
            fail("valid addresses were refused")
            return
        }
        Prefs.preferLocal = true
        // localVerified is left at its default (false), exactly the state this commit ships in.
        guard Prefs.localVerified == false else {
            fail("localVerified must default to false")
            return
        }
        guard Prefs.preferredAddress(preferLocal: true) == "https://cratarr.example" else {
            fail("unverified local must lose to public, got: \(String(describing: Prefs.preferredAddress(preferLocal: true)))")
            return
        }
    }

    // MARK: - d) verified + preferLocal picks local

    func testChooserReturnsLocalOnceVerifiedAndPreferred() {
        guard (try? Prefs.setAddress("https://cratarr.example", key: Prefs.publicAddressKey)) != nil,
              (try? Prefs.setAddress("http://cratarr.home:8082", key: Prefs.localAddressKey)) != nil else {
            fail("valid addresses were refused")
            return
        }
        Prefs.preferLocal = true
        Prefs.localVerified = true
        guard Prefs.preferredAddress(preferLocal: true) == "http://cratarr.home:8082" else {
            fail("verified + preferLocal must return local, got: \(String(describing: Prefs.preferredAddress(preferLocal: true)))")
            return
        }
    }

    // MARK: - e) preferLocal false: public wins regardless

    func testChooserReturnsPublicWhenPreferLocalIsFalse() {
        guard (try? Prefs.setAddress("https://cratarr.example", key: Prefs.publicAddressKey)) != nil,
              (try? Prefs.setAddress("http://cratarr.home:8082", key: Prefs.localAddressKey)) != nil else {
            fail("valid addresses were refused")
            return
        }
        Prefs.preferLocal = false
        Prefs.localVerified = true
        guard Prefs.preferredAddress(preferLocal: false) == "https://cratarr.example" else {
            fail("preferLocal false must return public even when verified, got: \(String(describing: Prefs.preferredAddress(preferLocal: false)))")
            return
        }
    }

    // MARK: - defaults are the safe defaults

    func testEverythingDefaultsToSafeValues() {
        guard Prefs.publicAddress == nil,
              Prefs.localAddress == nil,
              Prefs.preferLocal == false,
              Prefs.playerName == nil,
              Prefs.localVerified == false else {
            fail("a fresh suite must default to empty/false")
            return
        }
        guard Prefs.preferredAddress(preferLocal: true) == nil else {
            fail("with nothing stored the chooser must return nil, got: \(String(describing: Prefs.preferredAddress(preferLocal: true)))")
            return
        }
    }
}
