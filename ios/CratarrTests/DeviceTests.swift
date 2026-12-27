import XCTest

@testable import Cratarr

/// DEV-1/2/3 — the `device` ask answered with every field the page type-guards
/// (app.svelte.ts:209-272), `device-set` applied and echoed back in `app`, and the page's own
/// preferences (`page-prefs`, prefs.svelte.ts:860) persisted. The mobileData control is D5
/// (`protocol/README.md`, drift D5): Android never applied it; iOS must.
///
/// House rules are `KindsTests.swift`'s: never `throw` and never `XCTUnwrap`; the web-view
/// round trip polls the parked reply on the main queue with a runloop wait; no network (the
/// queue's transport is `TestRig.NoTransport`, the weather is fixed).
@MainActor
final class DeviceTests: XCTestCase {

    // MARK: - rigs

    private func freshPrefs(_ label: String) {
        guard let d = UserDefaults(suiteName: "cratarr.tests.device.\(label).\(UUID().uuidString)") else {
            XCTFail("could not build a defaults suite"); return
        }
        Prefs.useDefaults(d)
    }

    /// A kept surface over a temp store, with the weather fixed, so the device-set rules can be
    /// judged against a known day.
    private func keptSurface(dir: String, env: any KeptEnvironment = FixedKeptEnvironment())
        -> (KeptSurface, URL)? {
        guard let root = makeTempDir(dir), let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build the kept fixtures"); return nil
        }
        let manager = DownloadManager(storeRoot: root, transport: TestRig.NoTransport())
        let identity = SessionIdentity(fixedWho: "@alice")
        let downloads = DownloadsSurface(manager: manager, serverBase: base, identity: identity)
        let kept = KeptSurface(store: KeptStore(storeRoot: root), manager: manager,
                               serverBase: base, identity: identity,
                               environment: env, downloads: downloads)
        return (kept, root)
    }

    private func makeTempDir(_ label: String) -> URL? {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("cratarr.tests.device.\(label).\(UUID().uuidString)")
        guard (try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)) != nil else {
            return nil
        }
        return dir
    }

    /// A downloads surface the test owns, so no `.shared` (the machine's real identity) is read.
    private func downloadsSurface(dir: String) -> DownloadsSurface? {
        guard let root = makeTempDir(dir), let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build the downloads fixtures"); return nil
        }
        return DownloadsSurface(
            manager: DownloadManager(storeRoot: root, transport: TestRig.NoTransport()),
            serverBase: base, identity: SessionIdentity(fixedWho: "@alice"))
    }

    // MARK: DEV-1 — the `device` ask

    /// Every field the page's `app` handler names is on the message — a missing one is a field
    /// the page reads as a default and shows as a fact about this device.
    func testDeviceAnswersEveryAppFieldThePageTypeGuards() {
        freshPrefs("answer")
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        CratarrApp.postMessage('{"type":"device"}');
        </script></body></html>
        """
        guard let surface = downloadsSurface(dir: "answer.downloads"),
              let rig = TestRig.page(html: html, downloads: surface) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        guard let reply = rig.waitForReply(containing: "\"app\"") else {
            XCTFail("the page never received the app answer"); return
        }
        guard let data = reply.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            XCTFail("the answer is not JSON: \(reply)"); return
        }
        let guarded = ["type", "version", "player", "stayReady", "batteryAllowed", "outputs",
                       "output", "known", "ordered", "downloadQuality", "mobileData",
                       "downloadOverMobile", "syncBudgetGb", "syncOnlyCharging", "levelling",
                       "levelUnknown", "refused", "server", "public", "local", "localRefused",
                       "preferLocal", "inUse", "mode", "target", "deviceMusic", "localMode",
                       "turnsRound"]
        let missing = guarded.filter { object[$0] == nil }
        guard missing.isEmpty else {
            XCTFail("the app answer is missing fields the page type-guards: \(missing)"); return
        }
        guard (object["batteryAllowed"] as? Bool) == false else {
            XCTFail("iOS has no battery answer: batteryAllowed must be false"); return
        }
        guard let outputs = object["outputs"] as? [Any], outputs.isEmpty else {
            XCTFail("iOS enumerates no audio routes: outputs must be empty"); return
        }
        guard object["output"] is NSNull else {
            XCTFail("with no enumerated outputs the choice must be null (Automatic)"); return
        }
        guard (object["mode"] as? String) == "cratarr" else {
            XCTFail("iOS has no mode switching: mode must be cratarr"); return
        }
        guard let player = object["player"] as? String, !player.isEmpty else {
            XCTFail("the app answer names no player"); return
        }
    }

    /// `player` is the stored preference; only an unset one falls back to the device's name.
    func testPlayerComesFromThePrefWithTheDeviceNameAsFallback() {
        freshPrefs("player")
        guard let unnamed = AppMessage.make()["player"] as? String, !unnamed.isEmpty else {
            XCTFail("an unnamed player falls back to the device name, got nothing"); return
        }
        Prefs.playerName = "Iso's iPhone"
        guard let named = AppMessage.make()["player"] as? String else {
            XCTFail("the app answer carries no player"); return
        }
        guard named == "Iso's iPhone" else {
            XCTFail("the player preference did not name the answer: \(named)"); return
        }
    }

    // MARK: DEV-2 — `device-set`

    /// The scalar preferences are stored exactly as the page sent them, and the answer echoes
    /// them. D5 says Android never applied these; iOS does.
    func testDeviceSetAppliesTheScalarPrefs() {
        freshPrefs("scalars")
        let body = """
        {"type":"device-set","player":"Iso's iPhone","downloadQuality":"smaller",
         "mobileData":"none","syncBudgetGb":3,"syncOnlyCharging":true,
         "levelling":false,"levelUnknown":"untouched","stayReady":true}
        """
        DeviceSetKind().handle(body, in: BridgeContext(webView: nil, player: nil))
        guard Prefs.playerName == "Iso's iPhone" else {
            XCTFail("player not stored: \(String(describing: Prefs.playerName))"); return
        }
        guard Prefs.downloadQuality == "smaller" else {
            XCTFail("downloadQuality not stored: \(Prefs.downloadQuality)"); return
        }
        guard Prefs.mobileData == "none" else {
            XCTFail("mobileData not stored: \(Prefs.mobileData)"); return
        }
        guard Prefs.syncBudgetGb == 3 else {
            XCTFail("syncBudgetGb not stored: \(Prefs.syncBudgetGb)"); return
        }
        guard Prefs.syncOnlyCharging else {
            XCTFail("syncOnlyCharging not stored"); return
        }
        guard Prefs.levelling == false else {
            XCTFail("levelling off was not stored: \(Prefs.levelling)"); return
        }
        guard Prefs.levelUnknown == "untouched" else {
            XCTFail("levelUnknown not stored: \(Prefs.levelUnknown)"); return
        }
        guard Prefs.stayReady else {
            XCTFail("stayReady was not stored"); return
        }
    }

    /// The D5 control, applied to the kept rules: `none` refuses downloads on an expensive
    /// interface entirely, `notDownloads` holds them off Wi-Fi, `all` holds nothing.
    func testMobileDataIsAppliedToTheKeptRules() {
        freshPrefs("mobiledata")
        guard let (kept, _) = keptSurface(
            dir: "mobiledata",
            env: FixedKeptEnvironment(hasNetwork: true, isWifi: false,
                                      isExpensive: true, isCharging: true)) else { return }
        let context = BridgeContext(webView: nil, player: nil, kept: kept)
        DeviceSetKind().handle(
            "{\"type\":\"device-set\",\"mobileData\":\"none\"}", in: context)
        guard kept.store.document().noExpensive == true,
              KeptReport.waitingReason(wifiOnly: kept.store.document().wifiOnly,
                                       requireCharging: kept.store.document().requireCharging,
                                       noExpensive: kept.store.document().noExpensive,
                                       in: kept.environment) == "network" else {
            XCTFail("mobileData none did not refuse downloads on the expensive interface: "
                    + "\(kept.store.document())"); return
        }
        DeviceSetKind().handle(
            "{\"type\":\"device-set\",\"mobileData\":\"notDownloads\"}", in: context)
        guard kept.store.document().wifiOnly == true,
              kept.store.document().noExpensive == false,
              KeptReport.waitingReason(wifiOnly: true, requireCharging: nil,
                                       noExpensive: false,
                                       in: FixedKeptEnvironment(hasNetwork: true, isWifi: true,
                                                                isExpensive: false,
                                                                isCharging: true)) == nil else {
            XCTFail("mobileData notDownloads did not become the Wi-Fi rule: "
                    + "\(kept.store.document())"); return
        }
        DeviceSetKind().handle(
            "{\"type\":\"device-set\",\"mobileData\":\"all\"}", in: context)
        guard kept.store.document().wifiOnly == false,
              kept.store.document().noExpensive == false,
              KeptReport.waitingReason(wifiOnly: false, requireCharging: nil, noExpensive: false,
                                       in: FixedKeptEnvironment(hasNetwork: true, isWifi: false,
                                                                isExpensive: true,
                                                                isCharging: true)) == nil else {
            XCTFail("mobileData all did not lift the rules: \(kept.store.document())"); return
        }
    }

    /// The budget is bytes in the kept store; `0` GB is no limit at all.
    func testSyncBudgetGbSetsTheKeptBudgetInBytesAndZeroLiftsIt() {
        freshPrefs("budget")
        guard let (kept, _) = keptSurface(dir: "budget") else { return }
        let context = BridgeContext(webView: nil, player: nil, kept: kept)
        DeviceSetKind().handle("{\"type\":\"device-set\",\"syncBudgetGb\":3}", in: context)
        guard kept.store.document().budgetBytes == 3_000_000_000 else {
            XCTFail("3 GB did not become 3e9 bytes: \(String(describing: kept.store.document().budgetBytes))")
            return
        }
        DeviceSetKind().handle("{\"type\":\"device-set\",\"syncBudgetGb\":0}", in: context)
        guard kept.store.document().budgetBytes == nil else {
            XCTFail("0 GB must lift the budget: \(String(describing: kept.store.document().budgetBytes))")
            return
        }
    }

    /// `syncOnlyCharging` is the kept schedule's charging rule.
    func testSyncOnlyChargingRequiresCharging() {
        freshPrefs("charging")
        guard let (kept, _) = keptSurface(dir: "charging") else { return }
        DeviceSetKind().handle(
            "{\"type\":\"device-set\",\"syncOnlyCharging\":true}",
            in: BridgeContext(webView: nil, player: nil, kept: kept))
        guard kept.store.document().requireCharging == true else {
            XCTFail("syncOnlyCharging did not reach the kept rules: \(kept.store.document())")
            return
        }
    }

    /// The addresses: `server` is the legacy alias for `public`; an empty `local` clears it;
    /// `preferLocal` is stored.
    func testServerIsTheLegacyAliasForPublicAndEmptyLocalClears() {
        freshPrefs("addresses")
        try? Prefs.setLocalAddress("http://cratarr.example:8080")
        DeviceSetKind().handle(
            "{\"type\":\"device-set\",\"server\":\"https://cratarr.example\",\"local\":\"\",\"preferLocal\":true}",
            in: BridgeContext(webView: nil, player: nil))
        guard Prefs.publicAddress == "https://cratarr.example" else {
            XCTFail("server was not stored as the public address: \(String(describing: Prefs.publicAddress))")
            return
        }
        guard Prefs.localAddress == nil else {
            XCTFail("an empty local did not clear the local address: \(String(describing: Prefs.localAddress))")
            return
        }
        guard Prefs.preferLocal else {
            XCTFail("preferLocal was not stored"); return
        }
    }

    /// An address nothing can be is refused and named back, so the page's field shows the
    /// address kept again (Android MainActivity.kt:731-750).
    func testAnInvalidAddressIsRefusedAndNamedBack() {
        freshPrefs("refused")
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        CratarrApp.postMessage('{"type":"device-set","local":"htp://nas"}');
        </script></body></html>
        """
        guard let surface = downloadsSurface(dir: "refused.downloads"),
              let rig = TestRig.page(html: html, downloads: surface) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        guard let reply = rig.waitForReply(containing: "\"app\"") else {
            XCTFail("the page never received the app answer"); return
        }
        guard let data = reply.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              (object["refused"] as? String) == "htp://nas" else {
            XCTFail("the refused address was not named back: \(reply)"); return
        }
        guard Prefs.localAddress == nil else {
            XCTFail("a refused address must not be kept: \(String(describing: Prefs.localAddress))")
            return
        }
    }

    /// Start and stop is echoed as the stored object, so the app's player holds the page's choice.
    func testStartStopIsEchoedAsTheStoredObject() {
        freshPrefs("startstop")
        let sent = "{\"mode\":\"ramp\",\"ms\":800,\"stopMs\":400,\"skips\":true,\"rewind\":false}"
        DeviceSetKind().handle(
            "{\"type\":\"device-set\",\"startStop\":\(sent)}",
            in: BridgeContext(webView: nil, player: nil))
        guard Prefs.startStopJSON != nil else {
            XCTFail("startStop was not stored"); return
        }
        guard let echoed = AppMessage.make()["startStop"] as? [String: Any],
              (echoed["mode"] as? String) == "ramp",
              (echoed["ms"] as? Int) == 800 else {
            XCTFail("the stored startStop was not echoed: \(String(describing: AppMessage.make()["startStop"]))")
            return
        }
    }

    // MARK: DEV-3 — `page-prefs`

    /// All three fields persist: the device's settings, the person's own under their key, and
    /// whose those own are.
    func testPagePrefsPersistsTheDevicePrefsTheOwnPrefsAndTheirOwner() {
        freshPrefs("pageprefs")
        let device = "{\"theme\":\"dark\",\"animations\":false}"
        let own = "{\"hiddenLibraries\":[]}"
        PagePrefsKind().handle(
            "{\"type\":\"page-prefs\",\"prefs\":\(Self.jsString(device)),"
                + "\"mine\":\(Self.jsString(own)),\"who\":\"@ann\"}",
            in: BridgeContext(webView: nil, player: nil))
        guard Prefs.pagePrefs == device else {
            XCTFail("the device prefs were not stored: \(String(describing: Prefs.pagePrefs))"); return
        }
        guard Prefs.pagePrefsWho == "@ann" else {
            XCTFail("the owner was not stored: \(String(describing: Prefs.pagePrefsWho))"); return
        }
        guard Prefs.pagePrefsOf("@ann") == own else {
            XCTFail("the person's own were not stored under them: "
                    + "\(String(describing: Prefs.pagePrefsOf("@ann")))"); return
        }
    }

    /// The restore script, the pure half of the WebShell's document-start injection (Android's
    /// keepPagePrefs, MainActivity.kt:981-995): the stored device settings land in
    /// `localStorage` as `cratarr-prefs` — always with the tape deck off (the deck is out of
    /// the app by the owner's order of 2026-12-27) — the person's own as `cratarr-prefs<who>`,
    /// and whose those own are as `cratarr-who` — before the page's own script runs.
    func testTheRestoreScriptWritesTheStoredPrefsIntoLocalStorageBeforeThePageRuns() {
        let script = PagePrefsRestore.script(prefs: "{\"theme\":\"dark\"}",
                                             who: "@ann", mine: "{\"hiddenLibraries\":[]}")
        guard script.contains("localStorage.setItem('cratarr-prefs', \"{\\\"tapeDeck\\\":\\\"off\\\",\\\"theme\\\":\\\"dark\\\"}\");") else {
            XCTFail("the device settings were not injected as cratarr-prefs: \(script)"); return
        }
        guard script.contains("localStorage.setItem(\"cratarr-prefs@ann\", \"{\\\"hiddenLibraries\\\":[]}\");") else {
            XCTFail("the person's own were not injected under their key: \(script)"); return
        }
        // The page's account.ts JSON.parses `cratarr-who`, so the value stored must be a JSON
        // string of the BARE name: `"ann"`, not `@ann` (which would parse as a user named @ann).
        guard script.contains("localStorage.setItem('cratarr-who', \"\\\"ann\\\"\")") else {
            XCTFail("the owner was not injected as a JSON bare name: \(script)"); return
        }
        let empty = PagePrefsRestore.script(prefs: nil, who: nil, mine: nil)
        guard empty.contains("localStorage.setItem('cratarr-prefs', \"{\\\"tapeDeck\\\":\\\"off\\\"}\");") else {
            XCTFail("nothing stored must still inject the tape off as cratarr-prefs: \(empty)"); return
        }
        // No owner (nil, or the page's `-`) must store JSON `null`, not a user named `nobody`.
        guard empty.contains("localStorage.setItem('cratarr-who', \"null\")") else {
            XCTFail("no owner must inject JSON null for cratarr-who: \(empty)"); return
        }
        let dash = PagePrefsRestore.script(prefs: "{\"a\":1}", who: "-", mine: "{}")
        guard dash.contains("localStorage.setItem('cratarr-who', \"null\")"),
              dash.contains("cratarr-prefs-") else {
            XCTFail("the page's `-` owner must be JSON null over the `cratarr-prefs-` key: \(dash)")
            return
        }
    }

    /// The owner's order (2026-12-27): the tape deck stays out of the app until much later —
    /// so the restored device settings must always carry `tapeDeck: off`, whatever the page
    /// stored (the page's own default is `effects`). NOT because the knob is refused: the knob
    /// follows the wind stream (`PlayerOps.canWind`) and is live on main (PB-19).
    func testTheRestoredDevicePrefsAlwaysSayTheTapeIsOff() {
        let script = PagePrefsRestore.script(
            prefs: "{\"theme\":\"dark\",\"tapeDeck\":\"effects\"}", who: "@ann", mine: nil)
        guard script.contains("\\\"tapeDeck\\\":\\\"off\\\"") else {
            XCTFail("the restored settings did not force the tape deck off: \(script)"); return
        }
        guard script.contains("localStorage.setItem('cratarr-prefs', \"{\\\"tapeDeck\\\":\\\"off\\\",\\\"theme\\\":\\\"dark\\\"}\");") else {
            XCTFail("the stored settings were lost instead of only the tape deck set: \(script)")
            return
        }
    }

    /// Nothing stored is no longer nothing: the tape must still be off, so an empty restore
    /// writes exactly `{"tapeDeck":"off"}` — and nothing else.
    func testTheRestoreScriptWritesTheTapeOffWhenNothingWasStored() {
        let script = PagePrefsRestore.script(prefs: nil, who: "@ann", mine: nil)
        guard script.contains("localStorage.setItem('cratarr-prefs', \"{\\\"tapeDeck\\\":\\\"off\\\"}\");") else {
            XCTFail("nothing stored must still inject the tape off as cratarr-prefs: \(script)")
            return
        }
    }

    /// Settings that do not parse as a JSON object cannot carry the tape either: they still
    /// restore as exactly `{"tapeDeck":"off"}`.
    func testTheRestoreScriptWritesTheTapeOffWhenTheStoredPrefsAreNotAnObject() {
        for broken in ["not json", "[1,2]"] {
            let script = PagePrefsRestore.script(prefs: broken, who: "@ann", mine: nil)
            guard script.contains("localStorage.setItem('cratarr-prefs', \"{\\\"tapeDeck\\\":\\\"off\\\"}\");") else {
                XCTFail("unparseable settings \(broken) must still inject the tape off: \(script)")
                return
            }
        }
    }

    /// The page sends `public` (`app.svelte.ts:144-146`), `server` only as its legacy alias
    /// (Android MainActivity.kt:717-718 prefers `public`): both land in the public address.
    func testPublicIsHonouredAndServerRemainsItsAlias() {
        freshPrefs("public")
        DeviceSetKind().handle(
            "{\"type\":\"device-set\",\"public\":\"https://cratarr.example\"}",
            in: BridgeContext(webView: nil, player: nil))
        guard Prefs.publicAddress == "https://cratarr.example" else {
            XCTFail("`public` was ignored: \(String(describing: Prefs.publicAddress))"); return
        }
        DeviceSetKind().handle(
            "{\"type\":\"device-set\",\"server\":\"https://other.example\"}",
            in: BridgeContext(webView: nil, player: nil))
        guard Prefs.publicAddress == "https://other.example" else {
            XCTFail("`server` stopped working as the alias: \(String(describing: Prefs.publicAddress))")
            return
        }
    }

    /// An invalid `public` is refused and named back, exactly like an invalid `local` — never
    /// swallowed (Android MainActivity.kt:731-750).
    func testAnInvalidPublicAddressIsRefusedAndNamedBack() {
        freshPrefs("publicrefused")
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        CratarrApp.postMessage('{"type":"device-set","public":"htp://nas"}');
        </script></body></html>
        """
        guard let surface = downloadsSurface(dir: "publicrefused.downloads"),
              let rig = TestRig.page(html: html, downloads: surface) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        guard let reply = rig.waitForReply(containing: "\"app\"") else {
            XCTFail("the page never received the app answer"); return
        }
        guard let data = reply.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              (object["refused"] as? String) == "htp://nas" else {
            XCTFail("the refused public address was not named back: \(reply)"); return
        }
        guard Prefs.publicAddress == nil else {
            XCTFail("a refused public address must not be kept: \(String(describing: Prefs.publicAddress))")
            return
        }
    }

    /// JSON `null` is the page's Automatic: it must CLEAR the choice, not be silently ignored
    /// by the `as? String` read.
    func testSwitchingBackToAutomaticClearsTheOutputChoice() {
        freshPrefs("outputnull")
        Prefs.output = "airplay"
        DeviceSetKind().handle("{\"type\":\"device-set\",\"output\":null}",
                               in: BridgeContext(webView: nil, player: nil))
        guard Prefs.output == nil else {
            XCTFail("an output null did not clear the choice: \(String(describing: Prefs.output))")
            return
        }
    }

    /// The budget is a number preference: a JSON boolean or a negative number is IGNORED, never
    /// stored (Android MainActivity.kt:771-774 refuses an out-of-range one the same way).
    func testAnInvalidSyncBudgetIsIgnored() {
        freshPrefs("budgetbad")
        Prefs.syncBudgetGb = 5
        DeviceSetKind().handle("{\"type\":\"device-set\",\"syncBudgetGb\":-2}",
                               in: BridgeContext(webView: nil, player: nil))
        DeviceSetKind().handle("{\"type\":\"device-set\",\"syncBudgetGb\":true}",
                               in: BridgeContext(webView: nil, player: nil))
        guard Prefs.syncBudgetGb == 5 else {
            XCTFail("an invalid budget was stored instead of ignored: \(Prefs.syncBudgetGb)"); return
        }
    }

    /// The re-install must land as a `WKUserScript` again — the way the WebShell installs it at
    /// document start — so a navigation before the relaunch runs the FRESH restore script, not
    /// the stale one `evaluateJavaScript` leaves behind.
    func testPagePrefsReinstallsTheRestoreScriptAsAUserScript() {
        freshPrefs("reinstall")
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        </script></body></html>
        """
        guard let rig = TestRig.page(html: html) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        rig.send("{\"type\":\"page-prefs\",\"prefs\":\"{\\\"theme\\\":\\\"dark\\\"}\",\"mine\":\"{}\",\"who\":\"@bob\"}")
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.5))
        let scripts = rig.webView.configuration.userContentController.userScripts
        guard scripts.count == 3 else {
            XCTFail("the re-install must keep the bridge, restore and console scripts, got \(scripts.count)")
            return
        }
        // The console script is re-added last (see PagePrefsRestore.reinstall), so the fresh
        // restore script is second to last.
        guard let restore = scripts.dropLast().last,
              restore.injectionTime == .atDocumentStart,
              restore.isForMainFrameOnly else {
            XCTFail("the restore script was not re-installed at document start for the main frame")
            return
        }
        guard restore.source.contains("localStorage.setItem('cratarr-who', \"\\\"bob\\\"\")") else {
            XCTFail("the re-installed script is stale: \(restore.source)"); return
        }
    }

    private static func jsString(_ raw: String) -> String {
        let escaped = raw
            .replacingOccurrences(of: "\\", with: "\\\\")
            .replacingOccurrences(of: "\"", with: "\\\"")
        return "\"\(escaped)\""
    }
}
