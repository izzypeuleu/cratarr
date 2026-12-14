//! SCENARIOS-RN2 RN2.4 and TN.3: a service's hold, decided by `hold::hear`, answer after answer. Each case is a source's waits and a
//! run of answers, each with the hold it sets. The same cases are `tests/vectors/holds.json`, for the other readers, written again
//! with `CRATARR_RULES_WRITE=1 cargo test -p cratarr-domain --test hold -- --ignored write`, only when the rule changes on purpose.

use cratarr_domain::hold::{Heard, Hold, JITTER_MOST_MS, Pace, Run, Waits, hear, jitter, pace};
use serde::Serialize;

/// MusicBrainz's waits: 5 s doubling to a minute; three unreachable answers in a row within two minutes.
const MUSICBRAINZ: Waits = Waits { first: 5, most: 60, count: 3, within: 120 };
/// AcoustID's: a minute doubling to a quarter hour.
const ACOUSTID: Waits = Waits { first: 60, most: 900, count: 3, within: 120 };

const T0: i64 = 1_800_000_000;
const U: Heard = Heard::Unreachable;
const A: Heard = Heard::Answered;
const L: Heard = Heard::Limit { said: None };
/// A limit answer saying `Retry-After: 1`.
const S1: Heard = Heard::Limit { said: Some(1) };

fn held(wait: u64, unreachable: bool) -> Option<Hold> {
    Some(Hold { wait, unreachable })
}

/// One answer of a case: seconds after T0, what it was, and the hold it sets.
#[derive(Serialize)]
struct Step {
    at: i64,
    heard: Heard,
    holds: Option<Hold>,
}

#[derive(Serialize)]
struct Case {
    row: &'static str,
    waits: Waits,
    steps: Vec<Step>,
}

fn case(row: &'static str, waits: Waits, steps: &[(i64, Heard, Option<Hold>)]) -> Case {
    Case { row, waits, steps: steps.iter().map(|&(at, heard, holds)| Step { at, heard, holds }).collect() }
}

fn cases() -> Vec<Case> {
    vec![
        case("two unreachable answers hold nothing; the third within the window holds its first", MUSICBRAINZ, &[(0, U, None), (10, U, None), (30, U, held(5, true))]),
        case(
            "each failed probe doubles the hold to its cap",
            MUSICBRAINZ,
            &[(0, U, None), (10, U, None), (30, U, held(5, true)), (35, U, held(10, true)), (45, U, held(20, true)), (65, U, held(40, true)), (105, U, held(60, true)), (165, U, held(60, true))],
        ),
        case("a probe answered ends the run: the next failure counts from one", MUSICBRAINZ, &[(0, U, None), (1, U, None), (2, U, held(5, true)), (8, A, None), (9, U, None), (10, U, None)]),
        case(
            "a failure past the window starts a new run",
            MUSICBRAINZ,
            &[(0, U, None), (10, U, None), (131, U, None), (140, U, None), (150, U, held(5, true))],
        ),
        case("a limit answer is an answer: it ends the unreachable run and holds for its limit", MUSICBRAINZ, &[(0, U, None), (1, U, None), (2, L, held(5, false)), (8, U, None), (9, U, None)]),
        case("limit answers in a row double, never counted as unreachable", MUSICBRAINZ, &[(0, L, held(5, false)), (6, L, held(10, false)), (17, L, held(20, false)), (40, L, held(40, false))]),
        // O4: the run keeps the wait it held, what it said too: the next in a row doubles from that.
        case("a limit's Retry-After holds for what it said, its run doubling on from it", ACOUSTID, &[(0, Heard::Limit { said: Some(30) }, held(30, false)), (31, L, held(60, false))]),
        case(
            "unreachability leaves the limit's run alone: a limit answer after it holds its first",
            MUSICBRAINZ,
            &[(0, U, None), (1, U, None), (2, U, held(5, true)), (8, L, held(5, false))],
        ),
        case("a threshold of one still needs two: one failure never holds", Waits { count: 1, ..MUSICBRAINZ }, &[(0, U, None), (1, U, held(5, true))]),
        case("AcoustID unreachable: a minute doubling to a quarter hour", ACOUSTID, &[(0, U, None), (5, U, None), (9, U, held(60, true)), (70, U, held(120, true)), (200, U, held(240, true)), (450, U, held(480, true)), (940, U, held(900, true))]),
        // PC1 (Lidarr's escalation ladder): an answer steps the limit's run down a rung, not back to its start.
        case("an answer steps the limit's run down a rung, not back to its start", MUSICBRAINZ, &[(0, L, held(5, false)), (6, L, held(10, false)), (17, L, held(20, false)), (40, A, None), (41, L, held(20, false))]),
        case("answers in a row step it down to its first, then end it", MUSICBRAINZ, &[(0, L, held(5, false)), (6, L, held(10, false)), (17, A, None), (18, A, None), (19, L, held(5, false))]),
        // O4: MusicBrainz saying a second each time: held what it said, then doubling from it to its cap, never below what it said.
        case("a Retry-After of a second in a row doubles from it to its cap", MUSICBRAINZ, &[(0, S1, held(1, false)), (2, S1, held(2, false)), (5, S1, held(4, false)), (10, S1, held(8, false)), (19, S1, held(16, false)), (36, S1, held(32, false)), (69, S1, held(60, false)), (130, S1, held(60, false)), (191, S1, held(60, false)), (252, S1, held(60, false))]),
        // O4: a Retry-After above the cap holds what it said; the next in a row doubles from it, capped.
        case("a Retry-After above the cap holds what it said", MUSICBRAINZ, &[(0, Heard::Limit { said: Some(120) }, held(120, false)), (121, L, held(60, false))]),
        // O4: a first of nothing holds nothing until a limit says how long; the run doubles from what it said.
        case(
            "a first of nothing holds nothing until a limit says how long",
            Waits { first: 0, ..MUSICBRAINZ },
            &[(0, L, held(0, false)), (1, L, held(0, false)), (2, Heard::Limit { said: Some(3) }, held(3, false)), (6, L, held(6, false))],
        ),
    ]
}

/// Each case's answers in turn: the holds `hear` sets are the case's.
#[test]
fn each_answer_sets_the_hold_its_case_says() {
    for c in cases() {
        let mut run = Run::default();
        for s in &c.steps {
            let (next, hold) = hear(&run, s.heard, T0 + s.at, &c.waits);
            assert_eq!(hold, s.holds, "{} at +{} ({:?})", c.row, s.at, s.heard);
            run = next;
        }
    }
}

/// HL.1's row reads its trouble since the first answer of the run that holds it; an answer ends it.
#[test]
fn the_trouble_is_since_the_runs_first_answer() {
    let mut run = Run::default();
    for (at, heard) in [(0, U), (10, U), (30, U)] {
        run = hear(&run, heard, T0 + at, &MUSICBRAINZ).0;
    }
    assert_eq!(run.since, Some(T0), "since the first of the three");
    assert_eq!(hear(&run, U, T0 + 35, &MUSICBRAINZ).0.since, Some(T0), "a failed probe keeps it");
    assert_eq!(hear(&run, A, T0 + 40, &MUSICBRAINZ).0, Run::default(), "an answer ends it");
    let limited = hear(&Run::default(), L, T0 + 7, &MUSICBRAINZ).0;
    assert_eq!(limited.since, Some(T0 + 7), "a limit hold's since is its answer's");
}

/// MusicBrainz's background pace (O8, from production's refusals, 12-01 to 12-07: spells of 5 to 14 a minute, every one
/// `Retry-After: 1`): its rule's 1.1 s floor, a cap `C` of four times it, a step `S` that brings the cap back to the floor in ten
/// answers.
const MB_PACE: Pace = Pace { floor: 1100, cap: 4400, step: 330 };

/// The gaps `pace` gives answer after answer, from `gap`.
fn paced(mut gap: u64, heard: &[Heard], p: &Pace) -> Vec<u64> {
    heard.iter().map(|h| { gap = pace(gap, *h, p); gap }).collect()
}

/// O8 (red first; AIMD): a refusal at gap g gives min(2g, C); an answer gives max(g - S, floor); an unreachable answer leaves it.
/// A burst of refusals stops at C; ten answers after the cap return to the floor where 10·S ≥ C - floor; refusals and answers
/// alternating from the floor reach a gap above the floor, never past C; one refusal in five answers, production's busy spell,
/// keeps it between the floor and twice it.
#[test]
fn the_background_pace_follows_the_refusals() {
    let p = MB_PACE;
    assert_eq!(pace(1100, L, &p), 2200, "a refusal at the floor doubles it");
    assert_eq!(pace(3000, S1, &p), 4400, "a refusal past half the cap: the cap");
    assert_eq!(pace(2200, A, &p), 1870, "an answer narrows it a step");
    assert_eq!(pace(1300, A, &p), 1100, "never under the floor");
    assert_eq!(pace(1100, A, &p), 1100, "at the floor an answer leaves it");
    assert_eq!(pace(2200, U, &p), 2200, "an unreachable answer leaves it");
    assert_eq!(paced(1100, &[S1; 6], &p), [2200, 4400, 4400, 4400, 4400, 4400], "a burst of refusals stops at the cap");
    assert!(10 * p.step >= p.cap - p.floor, "C and S chosen so ten answers bring the cap back");
    assert_eq!(Pace::of(1100), p, "a source's pace from its floor: MusicBrainz's");
    assert_eq!(paced(4400, &[A; 10], &p).last(), Some(&1100), "ten answers after the cap: the floor");
    let alternating = paced(1100, &[S1, A, S1, A, S1, A, S1, A], &p);
    assert!(alternating.iter().all(|g| *g > 1100 && *g <= 4400), "alternating: above the floor, never past the cap: {alternating:?}");
    let spell: Vec<Heard> = (0..20).flat_map(|_| [S1, A, A, A, A]).collect();
    let gaps = paced(1100, &spell, &p);
    assert!(gaps.iter().all(|g| (1100..=2200).contains(g)), "one refusal in five answers: between the floor and twice it: {gaps:?}");
    assert_eq!(gaps.last(), Some(&1100), "and back at the floor after each spell's answers");
}

/// PC4 (AWS: jitter on every timer, a consistent one per server): a hold's end moved on by a tenth of it at most, half a minute at
/// most, the same for the same key; the keys spread it.
#[test]
fn a_holds_jitter_is_its_own_and_small() {
    for wait in [0u64, 5_000, 60_000, 3_600_000] {
        for key in [0u64, 1, 12_345, u64::MAX] {
            let j = jitter(wait, key);
            assert!(j <= (wait / 10).min(JITTER_MOST_MS), "{wait} {key}: {j}");
            assert_eq!(j, jitter(wait, key), "the same key, the same jitter");
        }
    }
    let spread: std::collections::BTreeSet<u64> = (0..100).map(|k| jitter(60_000, k * 7919)).collect();
    assert!(spread.len() > 50, "keys spread it: {}", spread.len());
}

/// The cases as the shared vectors say them: each run of answers, with the hold `hear` sets at each.
fn vectors() -> serde_json::Value {
    let cases: Vec<serde_json::Value> = cases()
        .into_iter()
        .map(|c| {
            let mut run = Run::default();
            let steps: Vec<Step> = c
                .steps
                .iter()
                .map(|s| {
                    let (next, holds) = hear(&run, s.heard, T0 + s.at, &c.waits);
                    run = next;
                    Step { at: s.at, heard: s.heard, holds }
                })
                .collect();
            serde_json::json!({ "row": c.row, "waits": c.waits, "steps": steps })
        })
        .collect();
    serde_json::json!({
        "about": "A service's hold (cratarr-domain hold.rs; SCENARIOS-RN2 RN2.4, TN.3): each case a source's waits (seconds: a hold's first, its cap, and its threshold of unreachability, `count` in a row within `within`) and its answers in turn, each `at` seconds after 1800000000, with the hold it sets (null: none). Written by `CRATARR_RULES_WRITE=1 cargo test -p cratarr-domain --test hold -- --ignored write`, only when the rule changes on purpose.",
        "cases": cases,
    })
}

const VECTORS: &str = include_str!("vectors/holds.json");

/// The shared cases are the rule's answers: the rule changed without its vectors written again fails here.
#[test]
fn the_vectors_are_the_rules_answers() {
    let kept: serde_json::Value = serde_json::from_str(VECTORS).expect("tests/vectors/holds.json reads");
    assert_eq!(kept, vectors(), "tests/vectors/holds.json is not what the rule answers: write it again, on purpose");
}

#[test]
#[ignore = "writes the vectors: only when the rule changes on purpose"]
fn write() {
    if std::env::var("CRATARR_RULES_WRITE").as_deref() != Ok("1") {
        return;
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/vectors/holds.json");
    std::fs::write(path, serde_json::to_string_pretty(&vectors()).unwrap() + "\n").unwrap();
}
