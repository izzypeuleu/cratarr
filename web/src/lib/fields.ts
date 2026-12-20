// What a field is, where a key or a gesture is the field's own (typing, selecting): an input, a text area, a choice, and anything
// written in as text, a name in place too (`contenteditable="plaintext-only"`). One list: Space and the arrows (lib/keyWind) and
// a sheet's drag (lib/sheetDrag) read it (the owner, 2026-12-20: "when focus is on any input field, this should not operate").
export const FIELDS = 'input, textarea, select, [contenteditable=""], [contenteditable="true"], [contenteditable="plaintext-only"]';
