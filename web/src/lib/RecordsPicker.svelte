<script lang="ts">
  // The Library's release types, beside back (lib/GlassPicker; lib/recordTypes): Records, then every type with records
  // with how many, most first; Type rows that no one type names (made in the Filter sheet, or several taken in) read
  // "Selected types" and tick each type they select (the owner, 2026-11-02). A tap picks one alone; a long-press takes
  // one in or out (the owner: "a quick way to modify the selection"); while several are ticked a tap does too (0.18.6, `tapTakes`).
  // APP-1 (the owner, 2026-12-03): a long-press from off leaves a type out, struck through; either gesture on a type taken in
  // or left out turns it off (lib/recordTypeRules `typeGesture`).
  import GlassPicker from './GlassPicker.svelte';
  import { tapStays, typeGestured, typesLabel, typesLeftOutNow, typesOffered, typesTickedNow } from './recordTypes.svelte';
</script>

<GlassPicker shown={typesLabel()} menuLabel="The Library shows" options={typesOffered()} chosen={typesTickedNow()} leftOut={typesLeftOutNow()} onchoose={(id) => typeGestured(id, 'tap')} tapHolds={tapStays} onstay={(id) => typeGestured(id, 'tap')} onhold={(id) => typeGestured(id, 'hold')} />
