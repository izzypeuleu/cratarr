package app.cratarr

import androidx.media3.common.MediaItem
import androidx.media3.common.Player

/**
 * The playing track's place as the rules count it (`rules::jump_place`, `rules::play_queued`): -1 with nothing in the queue;
 * the queue's length once it ended, its last track played too, so a tap there plays after all it played (SCENARIOS-PB PB.11j).
 */
internal fun playingPlace(p: Player): Int = when {
    p.mediaItemCount == 0 -> -1
    p.playbackState == Player.STATE_ENDED -> p.mediaItemCount
    else -> p.currentMediaItemIndex
}

/**
 * Puts the player's queue in the rules' order: [order] as places in it, from its length on one of [added]. Those it leaves
 * out are taken out, the rest moved to their places; the playing item stays the one that plays.
 */
internal fun arrange(p: Player, order: List<Int>, added: List<MediaItem>) {
    val len = p.mediaItemCount
    val kept = order.filter { it < len }.toSet()
    for (i in len - 1 downTo 0) if (i !in kept) p.removeMediaItem(i)
    val now = (0 until len).filter { it in kept }.toMutableList()
    order.forEachIndexed { k, from ->
        if (from >= len) {
            p.addMediaItem(k, added[from - len])
            now.add(k, from)
        } else {
            val at = now.indexOf(from)
            if (at != k) {
                p.moveMediaItem(at, k)
                now.add(k, now.removeAt(at))
            }
        }
    }
}
