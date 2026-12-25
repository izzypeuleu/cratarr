import XCTest

@testable import Cratarr

/// P2.6 — the two-address store and the safe-default chooser.
///
/// House rules for this target (learned the hard way, see BridgeTests.swift): never `throw` from a
/// test body and never `XCTUnwrap` — a thrown error here hangs CoreSymbolication for 10+ minutes —
/// so every failure path is `guard ... else { print; XCTFail; return }`.
final class PrefsTests: XCTestCase {

    private var suiteName: String!

    override func setUp() {
        super.setUp()
        suiteName = "app.cratarr.ios.tests.prefs." + UUID().uuidString
        guard let defaults = UserDefaults(suiteName: suiteName) else {
            XCTFail("could not open a defaults suite")
            return
        }
        defaults.removePersistentDomain(forName: suiteName)
        Prefs.useDefaults(defaults)
    }

    override func tearDown() {
        Prefs.useDefaults(.standard)
        if let suiteName { UserDefaults().removePersistentDomain(forName: suiteName) }
        suiteName = nil
        super.tearDown()
    }

    private func fail(_ what: String) {
        print("PrefsTests FAIL: \(what)")
        XCTFail(what)
    }

    /// The two addresses a normal install has, used by most tests below.
    @discardableResult
    private func storeBoth() -> Bool {
        guard (try? Prefs.setPublicAddress("https://cratarr.example")) != nil else {
            fail("a valid public address was refused")
            return false
        }
        guard (try? Prefs.setLocalAddress("http://cratarr.home:8082")) != nil else {
            fail("a valid local address was refused")
            return false
        }
        return true
    }

    // MARK: - a) round trip

    func testRoundTripSurvivesAFreshInstanceOverTheSameSuite() {
        guard storeBoth() else { return }
        Prefs.preferLocal = true
        Prefs.playerName = "Test Player"

        // A fresh instance reading the same suite must see every stored field.
        guard let fresh = UserDefaults(suiteName: suiteName) else {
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
        guard Prefs.preferLocal else {
            fail("preferLocal did not survive")
            return
        }
        guard Prefs.playerName == "Test Player" else {
            fail("playerName did not survive: \(String(describing: Prefs.playerName))")
            return
        }
        // The trust is deliberately NOT one of the surviving fields: it belongs to a process and a
        // pair of addresses, exactly as Reach.kt keeps it.
        guard Prefs.localVerified == false else {
            fail("the trust survived a fresh instance, which it must not")
            return
        }
    }

    /// What was validated must be what is stored: the trim happens once, in `ServerAddress`.
    func testAnAddressIsStoredTrimmed() {
        guard (try? Prefs.setPublicAddress("  https://cratarr.example\n")) != nil else {
            fail("a valid address with surrounding whitespace was refused")
            return
        }
        guard Prefs.publicAddress == "https://cratarr.example" else {
            fail("the raw value was stored instead of the normalised one: \(String(describing: Prefs.publicAddress))")
            return
        }
    }

    // MARK: - b) invalid addresses are refused, not stored

    func testInvalidAddressesAreRefusedAndDoNotOverwriteAGoodValue() {
        guard (try? Prefs.setPublicAddress("https://cratarr.example")) != nil else {
            fail("the good address was refused")
            return
        }
        let rejected = ["foo", "ftp://x", "", "   ", "$(CRATARR_SERVER_URL)", "https://"]
        for bad in rejected {
            guard (try? Prefs.setPublicAddress(bad)) == nil else {
                fail("\"\(bad)\" should have thrown InvalidAddressError")
                return
            }
            guard Prefs.publicAddress == "https://cratarr.example" else {
                fail("\"\(bad)\" overwrote the stored address: \(String(describing: Prefs.publicAddress))")
                return
            }
        }
        guard (try? Prefs.setLocalAddress("foo")) == nil,
              Prefs.localAddress == nil else {
            fail("an invalid local address was stored: \(String(describing: Prefs.localAddress))")
            return
        }
    }

    func testAnAddressCanBeCleared() {
        guard (try? Prefs.setLocalAddress("http://cratarr.home:8082")) != nil else {
            fail("a valid address was refused")
            return
        }
        guard (try? Prefs.setLocalAddress(nil)) != nil else {
            fail("clearing an address failed")
            return
        }
        guard Prefs.localAddress == nil else {
            fail("clearing left something behind: \(String(describing: Prefs.localAddress))")
            return
        }
    }

    // MARK: - c) the local address never wins unproven

    func testChooserReturnsPublicWhenLocalIsNotVerified() {
        guard storeBoth() else { return }
        Prefs.preferLocal = true
        // Nothing has proven anything: exactly the state this commit ships in.
        guard Prefs.localVerified == false else {
            fail("localVerified must be false until a proof marks it")
            return
        }
        guard Prefs.preferredAddress() == "https://cratarr.example" else {
            fail("unverified local must lose to public, got: \(String(describing: Prefs.preferredAddress()))")
            return
        }
        guard Prefs.preferredAddress(preferLocal: true) == "https://cratarr.example" else {
            fail("the explicit argument must not bypass the missing proof either")
            return
        }
    }

    // MARK: - d) proven + preferred picks local

    func testChooserReturnsLocalOnceVerifiedAndPreferred() {
        guard storeBoth() else { return }
        Prefs.preferLocal = true
        Prefs.markLocalTrusted()
        guard Prefs.localVerified else {
            fail("the pair in front of us was not recognised as trusted")
            return
        }
        guard Prefs.preferredAddress() == "http://cratarr.home:8082" else {
            fail("a proven, preferred local address was not used: \(String(describing: Prefs.preferredAddress()))")
            return
        }
    }

    /// The trust must not outlive the values it was recorded for. A trust that survived a change of
    /// address would vouch for a server it never saw — and on another Wi-Fi the same address may be
    /// someone else's.
    func testChangingEitherAddressDropsTheTrust() {
        guard storeBoth() else { return }
        Prefs.preferLocal = true
        Prefs.markLocalTrusted()

        guard (try? Prefs.setLocalAddress("http://cratarr.other:8082")) != nil else {
            fail("a valid replacement local address was refused")
            return
        }
        guard Prefs.localVerified == false else {
            fail("the trust survived a change of local address")
            return
        }
        guard Prefs.preferredAddress() == "https://cratarr.example" else {
            fail("used the new, unproven local address: \(String(describing: Prefs.preferredAddress()))")
            return
        }

        // The same for the public address: a trust is for a pair, not for a LAN address.
        Prefs.markLocalTrusted()
        guard (try? Prefs.setPublicAddress("https://other.example")) != nil else {
            fail("a valid replacement public address was refused")
            return
        }
        guard Prefs.localVerified == false else {
            fail("the trust survived a change of public address")
            return
        }
    }

    /// Clearing and restoring the same address must not resurrect a proof: the trust was dropped
    /// when the address went away, and writing the identical string back is not a new proof.
    func testClearingThenRestoringTheSameAddressDoesNotResurrectTheTrust() {
        guard storeBoth() else { return }
        Prefs.preferLocal = true
        Prefs.markLocalTrusted()
        guard Prefs.localVerified else {
            fail("the pair was not trusted to begin with")
            return
        }
        guard (try? Prefs.setLocalAddress(nil)) != nil else {
            fail("clearing the local address failed")
            return
        }
        guard Prefs.localVerified == false else {
            fail("the trust survived clearing the address")
            return
        }
        guard (try? Prefs.setLocalAddress("http://cratarr.home:8082")) != nil else {
            fail("restoring the same address failed")
            return
        }
        guard Prefs.localVerified == false else {
            fail("restoring the same address resurrected a trust that was never re-proven")
            return
        }
        guard Prefs.preferredAddress() == "https://cratarr.example" else {
            fail("an unproven local address was used after a round trip through nil: \(String(describing: Prefs.preferredAddress()))")
            return
        }
    }

    // MARK: - e) preferLocal false: public wins regardless

    func testChooserReturnsPublicWhenPreferLocalIsFalse() {
        guard storeBoth() else { return }
        Prefs.preferLocal = false
        Prefs.markLocalTrusted()
        guard Prefs.preferredAddress() == "https://cratarr.example" else {
            fail("local won without being preferred: \(String(describing: Prefs.preferredAddress()))")
            return
        }
    }

    /// Preferred and trusted but no local address stored: there is nothing to switch to.
    func testTrustedAndPreferredWithoutALocalAddressFallsBackToPublic() {
        guard (try? Prefs.setPublicAddress("https://cratarr.example")) != nil else {
            fail("a valid address was refused")
            return
        }
        Prefs.preferLocal = true
        Prefs.markLocalTrusted()
        guard Prefs.preferredAddress() == "https://cratarr.example" else {
            fail("chose something other than the public address: \(String(describing: Prefs.preferredAddress()))")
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
        guard Prefs.preferredAddress() == nil else {
            fail("with nothing stored the chooser must return nil, got: \(String(describing: Prefs.preferredAddress()))")
            return
        }
    }

    func testAnEmptyPlayerNameIsNoName() {
        Prefs.playerName = "Kitchen"
        guard Prefs.playerName == "Kitchen" else {
            fail("a player name did not stick")
            return
        }
        Prefs.playerName = ""
        guard Prefs.playerName == nil else {
            fail("an empty name was stored as a name: \(String(describing: Prefs.playerName))")
            return
        }
        // The setter and the getter must trim the same characters, or a name can be stored and then
        // read back as nothing.
        Prefs.playerName = "Kitchen\n"
        guard Prefs.playerName == "Kitchen" else {
            fail("a trailing newline left a name unreadable: \(String(describing: Prefs.playerName))")
            return
        }
        Prefs.playerName = "  \n "
        guard Prefs.playerName == nil else {
            fail("whitespace-only was stored as a name: \(String(describing: Prefs.playerName))")
            return
        }
    }

    // MARK: - the shared rule

    /// The rule `CratarrConfig` and `Prefs` both use, exercised directly: it decides whether a
    /// typed address can become the URL the web view loads.
    func testTheServerAddressRule() {
        guard ServerAddress.normalize("https://cratarr.example") == "https://cratarr.example" else {
            fail("a valid address was not normalised")
            return
        }
        guard ServerAddress.normalize("  http://cratarr.home:8082  ") == "http://cratarr.home:8082" else {
            fail("surrounding whitespace was not trimmed")
            return
        }
        for bad in ["", "   ", "foo", "ftp://x", "$(CRATARR_SERVER_URL)", "https://", "http:///path"] {
            guard ServerAddress.normalize(bad) == nil else {
                fail("accepted an address that is not one: \"\(bad)\"")
                return
            }
        }
        guard ServerAddress.url("https://cratarr.example") != nil else {
            fail("a valid address did not become a URL")
            return
        }
    }
}
