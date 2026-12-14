// A playlist's edit as its view saves it (decision 0023; SCENARIOS-DC1b LC11): the lines it showed (`expected`), what they become
// (`entries`), and the switch its rows were drawn with (`without`, as the rows' answer said it), so a line hidden by the switch keeps
// its place and the save is never refused because the switch changed meanwhile. Pure.

export type EditBody = { expected: string[]; entries: string[]; without: string[] };

export const editBody = (expected: readonly string[], entries: readonly string[], without: readonly string[]): EditBody => ({
  expected: [...expected],
  entries: [...entries],
  without: [...without],
});
