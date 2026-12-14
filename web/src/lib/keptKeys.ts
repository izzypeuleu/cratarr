// What a kept item is known by (decision 0038; lib/kept): its kind, source and id, the app's key. Pure, so the tests take it as it is.

export type KeptKind = 'album' | 'playlist' | 'crate' | 'artist';

/** The app's key of a kept item: `artist:cratarr/ar-201`. */
export const keptKey = (kind: KeptKind, source: string, id: string) => `${kind}:${source}/${id}`;

/** An artist's id as kept (UPG.6): its id where the page knows it (the app re-keys one kept by name to it), else its name, kept and
 *  syncing nothing until an artist of that name exists. */
export const keptArtist = (name: string, id?: string | null) => id || name;
