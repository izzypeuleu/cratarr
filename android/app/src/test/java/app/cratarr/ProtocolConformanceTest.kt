// P1.4: Kotlin conformance against the same fixtures the TypeScript guardrail
// (web/tests/app-fixtures.test.ts) and the Swift suite (ios/CratarrTests/
// ProtocolConformanceTests.swift) check, so all three languages agree on what
// conformance means. Everything is read from the repository: the gradle test
// working directory is android/app, so `../../protocol/…` reaches the spec and
// the fixtures — the repository files stay the single source of truth, nothing
// here duplicates them.
//
// The checks, mirroring the Swift suite one for one:
//   1. the fixture count equals the number of live (kind, direction) pairs, so
//      a fixture silently disappearing fails, and no fixture exists for a pair
//      nobody sends;
//   2. every fixture is filed in the directory its direction names, and its
//      `kind` block agrees with the file it sits in;
//   3. `message.type` is a kind the spec lists, and matches the file;
//   4. the direction implied by the directory is one the kind actually travels;
//   5. every top-level key of `message` is listed in types[kind].fields — a key
//      the spec does not list is a spec bug, and the failure says to fix the
//      spec;
//   6. where a message carries an `op` and the kind has an ops list, the op is
//      one of the listed values.

package app.cratarr

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/// The directory a direction's fixtures live in. File-level so the nested `Fixture` can use it:
/// a nested class cannot reach an outer instance member.
private fun folderOf(direction: String): String =
    if (direction == "page→app") "page-to-app" else "app-to-page"

class ProtocolConformanceTest {

    companion object {
        // The arrow app.json uses in `directions`, and the directory each direction lives in.
        private const val PAGE_TO_APP = "page→app"
        private const val APP_TO_PAGE = "app→page"
        private val directories = listOf(PAGE_TO_APP to "page-to-app", APP_TO_PAGE to "app-to-page")

        /** How many live (kind, direction) pairs README.md promises: one fixture per live pair. */
        private const val EXPECTED_LIVE_PAIRS = 55

        /** The five dead (kind, direction) pairs per protocol/fixtures/README.md. */
        private const val EXPECTED_DEAD_PAIRS = 5
    }

    /** One fixture as (kind name from the filename, direction from the directory, parsed JSON). */
    private data class Fixture(val name: String, val direction: String, val json: JSONObject) {
        val path: String get() = "${folderOf(direction)}/$name.json"
    }

    private val spec: JSONObject by lazy { JSONObject(File("../../protocol/app.json").readText()) }

    private val fixtures: List<Fixture> by lazy {
        directories.flatMap { (direction, folder) ->
            val dir = File("../../protocol/fixtures/$folder")
            dir.listFiles()!!.filter { it.name.endsWith(".json") }.map { file ->
                Fixture(file.name.removeSuffix(".json"), direction, JSONObject(file.readText()))
            }
        }.sortedBy { it.path }
    }

    // MARK: helpers over the spec

    /** One (kind, direction) pair that a sending side actually fills — the unit a fixture exists for. */
    private fun livePairs(): Set<Pair<String, String>> {
        val types = spec.getJSONObject("types")
        val live = mutableSetOf<Pair<String, String>>()
        for (kind in types.keys()) {
            val info = types.getJSONObject(kind)
            for (direction in info.getJSONArray("directions").let { a -> (0 until a.length()).map { a.getString(it) } }) {
                val sender = if (direction == PAGE_TO_APP) "page" else "android"
                if (info.getJSONObject("senders").optBoolean(sender, false)) live.add(kind to direction)
            }
        }
        return live
    }

    /** The (kind, direction) pairs whose sending side has no sender — the dead ones. */
    private fun deadPairCount(): Int {
        val types = spec.getJSONObject("types")
        var dead = 0
        for (kind in types.keys()) {
            val info = types.getJSONObject(kind)
            for (direction in info.getJSONArray("directions").let { a -> (0 until a.length()).map { a.getString(it) } }) {
                val sender = if (direction == PAGE_TO_APP) "page" else "android"
                if (!info.getJSONObject("senders").optBoolean(sender, false)) dead++
            }
        }
        return dead
    }

    private fun typeInfo(kind: String): JSONObject? =
        spec.getJSONObject("types").optJSONObject(kind)

    private fun messageOf(fixture: Fixture): JSONObject? {
        val message = fixture.json.optJSONObject("message")
        if (message == null) assertTrue("${fixture.path}: has no message object", false)
        return message
    }

    // MARK: 1 — the fixture population

    @Test
    fun fixturePopulationMatchesLivePairs() {
        val live = livePairs()
        assertTrue("app.json yields no live (kind, direction) pairs — the spec structure changed", live.isNotEmpty())

        // Exactly one fixture per live pair, none for a dead or unknown pair.
        val seen = mutableSetOf<Pair<String, String>>()
        for (fixture in fixtures) {
            val key = fixture.name to fixture.direction
            if (live.contains(key)) {
                assertTrue(
                    "duplicate fixture for ${fixture.name} (${fixture.direction})",
                    seen.add(key)
                )
            } else {
                assertTrue(
                    "protocol/fixtures/${fixture.path}: fixture for a (kind, direction) nobody sends " +
                        "(dead or unknown) — delete the fixture, or add the sender in app.json",
                    false
                )
            }
        }
        val missing = (live - seen).sortedWith(compareBy({ it.first }, { it.second }))
        for (key in missing) {
            assertTrue(
                "live kind ${key.first} (${key.second}) has no fixture — add " +
                    "protocol/fixtures/${folderOf(key.second)}/${key.first}.json " +
                    "(one file per live pair, see protocol/fixtures/README.md)",
                false
            )
        }
        assertEquals(
            "fixture count does not equal live (kind, direction) pair count",
            live.size, seen.size
        )

        // The numbers README.md documents: a fixture silently disappearing fails
        // here, and so does a pair gaining or losing its only sender without the
        // fixture following.
        assertEquals(
            "expected $EXPECTED_LIVE_PAIRS fixtures, found ${fixtures.size}",
            EXPECTED_LIVE_PAIRS, fixtures.size
        )
        assertEquals(
            "expected $EXPECTED_DEAD_PAIRS dead (kind, direction) pairs per protocol/fixtures/README.md, found ${deadPairCount()}",
            EXPECTED_DEAD_PAIRS, deadPairCount()
        )
    }

    // MARK: 2–4 — filing, message type, direction

    @Test
    fun everyFixtureIsFiledAndTypedCorrectly() {
        for (fixture in fixtures) {
            val kind = fixture.json.optJSONObject("kind")
            assertTrue("${fixture.path}: has no kind object", kind != null)

            // (a) the directory matches the kind named inside the message
            assertEquals(
                "${fixture.path}: kind.type does not match the filename — fix the fixture or its filename",
                fixture.name, kind!!.optString("type")
            )
            assertEquals(
                "${fixture.path}: kind.direction does not match the directory it sits in",
                fixture.direction, kind.optString("direction")
            )

            // (b) message.type is a kind the spec lists — and the kind it is filed under
            val message = messageOf(fixture) ?: continue
            val messageType = message.optString("type", "")
            assertTrue("${fixture.path}: message carries no type", messageType.isNotEmpty())
            assertEquals(
                "${fixture.path}: message.type does not match the filename",
                fixture.name, messageType
            )

            // (d) the direction implied by the directory is one this kind travels
            val info = typeInfo(messageType)
            assertTrue(
                "${fixture.path}: message.type \"$messageType\" is not a kind in app.json types — " +
                    "fix the fixture or add the kind to the spec",
                info != null
            )
            val directions = info!!.getJSONArray("directions")
                .let { a -> (0 until a.length()).map { a.getString(it) } }
            assertTrue(
                "${fixture.path}: kind $messageType does not travel ${fixture.direction} " +
                    "(app.json directions: $directions) — fix the fixture's directory or the spec",
                directions.contains(fixture.direction)
            )
        }
    }

    // MARK: 5 — every message key is listed in the spec

    @Test
    fun everyMessageKeyIsListedInTheSpec() {
        for (fixture in fixtures) {
            val message = messageOf(fixture) ?: continue
            val info = typeInfo(fixture.name) ?: continue
            val listed = info.getJSONArray("fields")
                .let { a -> (0 until a.length()).map { a.getString(it) } }.toSet()
            // `type` is how the message says what it is; app.json lists it as the kind, not a field.
            val extra = message.keys().asSequence().toList()
                .filter { it != "type" && !listed.contains(it) }.sorted()
            assertTrue(
                "${fixture.path}: key(s) ${extra.joinToString(", ")} not in types.${fixture.name}.fields — " +
                    "a fixture key the spec does not list is a spec bug: fix protocol/app.json, not the fixture",
                extra.isEmpty()
            )
        }
    }

    // MARK: 6 — op values are listed where the spec lists ops

    @Test
    fun messageOpsAreListedInTheSpec() {
        assertTrue("app.json has no ops map — the spec structure changed", spec.has("ops"))
        val ops = spec.getJSONObject("ops")
        for (fixture in fixtures) {
            val message = messageOf(fixture) ?: continue
            val op = message.optString("op", "")
            if (op.isEmpty()) continue
            val allowed = ops.optJSONArray(fixture.name) ?: continue
            val values = (0 until allowed.length()).map { allowed.getString(it) }
            assertTrue(
                "${fixture.path}: op \"$op\" is not in ops.${fixture.name} (${values.joinToString(", ")}) — " +
                    "fix the fixture or the spec's ops list",
                values.contains(op)
            )
        }
    }
}
