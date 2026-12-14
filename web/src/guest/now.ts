// What the guest page shows of what plays now (the guest portal, 0.10), apart from the page's calls so the tests can read it.
import type { GuestNow } from './api';

/** What plays now's cover, as the guest page shows it. */
export const nowCover = (playing: GuestNow | null): string | null => playing?.cover ?? null;
