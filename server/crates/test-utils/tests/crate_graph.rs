//! The crate graph's ratchet (0.20's gate check, started in 0.19; the owner, 2026-12-06: "a robust and clean infrastructure",
//! a fitness function as Building Evolutionary Architectures names it, held as a ratchet): the workspace's levels and its
//! heaviest chain's share of the production lines may fall, never rise. Each figure is held exactly: a change that lowers one
//! lowers it here too, in the same change, so the ratchet keeps what was won. 0.20's flattening lowers both, step by step.
//!
//! On 2026-12-06 (trunk 2b7d28b3b): 26 packages on 20 levels; the heaviest chain (server > api > app > health > incoming >
//! requests > records > listening > base > served > gate > clients > store > catalogue > media > core > domain > rules) holds
//! 88% of the production lines.

use std::path::Path;

use cratarr_test_utils::graph;

/// The longest chain of packages, counted in packages.
const LEVELS: usize = 18;
/// The heaviest chain's share of all production lines, in whole percent: held to within two points (lines move with every
/// change; a chain's share moves with them), never above.
const HEAVIEST_PERCENT: usize = 86;

#[test]
fn the_crate_graph_grows_no_taller_and_its_heaviest_chain_no_heavier() {
    let server = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let shape = graph::shape(&graph::workspace(&server).unwrap()).unwrap();
    let chain = shape.heaviest.join(" > ");
    assert!(shape.levels <= LEVELS, "{} levels, above the ratchet's {LEVELS}: a dependency made a longer chain (the heaviest: {chain})", shape.levels);
    assert_eq!(shape.levels, LEVELS, "{} levels, below the ratchet's {LEVELS}: lower LEVELS to {} in this change", shape.levels, shape.levels);
    let percent = shape.heaviest_percent();
    assert!(percent <= HEAVIEST_PERCENT, "the heaviest chain holds {percent}% of the lines, above the ratchet's {HEAVIEST_PERCENT}%: {chain}");
    assert!(percent + 2 > HEAVIEST_PERCENT, "the heaviest chain holds {percent}%, two points below the ratchet's {HEAVIEST_PERCENT}%: lower it to {percent} in this change");
}
