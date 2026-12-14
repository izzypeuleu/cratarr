// What a sheet's item copies when its head is tapped (lib/MenuSheet). Pure.

/** The item a sheet is about: its title, and who it is by where it is by someone (a record's or a track's artist, a work's
 *  composers); none for an artist, a label, a crate or a playlist. */
export type SheetItem = { title: string; by?: string | null };

/** The text a tap on the item copies (0.19.4, the owner 2026-12-11: one path for every sheet): "By – Title" (the usual,
 *  the owner 2026-10-24, Discover's sheet), the title alone for an item by no one; none for no title. */
export function itemCopy(item: SheetItem | null | undefined): string | null {
  const title = item?.title.trim();
  if (!title) return null;
  const by = item?.by?.trim();
  return by ? `${by} – ${title}` : title;
}
