// An artist's one picture (SCENARIOS-DC3 PIC): the server's field (`picture`, generated ArtistPicture) on every answer naming an artist
// here, resolved once by the server (PIC.1). The page never picks one: it draws the field's address, or the artist's stand-in where
// the field is the stand-in or absent. The address is versioned (`?v=`, PIC.5), so a changed picture is a new address. Pure.
import type { ArtistPicture } from './generated/ArtistPicture';

/** What an artist's picture shows from: the field's address; none for the stand-in, or where no field came. */
export const pictureOf = (p: ArtistPicture | null | undefined): string | null => (p && !p.stand_in ? (p.url ?? null) : null);

/** Whether an address is an artist's picture (`/api/artists/<id>/photo`), never a record's cover: the "no cover" memory never keeps
 *  one (PIC.5). */
export const isArtistPicture = (src: string): boolean => /^\/api\/artists\/[^/?]+\/photo(?:\?|$)/.test(src);
