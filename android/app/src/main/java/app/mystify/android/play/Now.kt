package app.mystify.android.play

enum class Repeat { OFF, CONTEXT, TRACK }

data class Song(
    val uri: String,
    val title: String,
    val artist: String,
    val image: String?,
    val uid: String = "",
    val queued: Boolean = false,
)

/** What plays, wherever it plays. */
data class Now(
    val song: Song,
    /** A file that Mystify plays itself, as opposed to a song on Spotify. */
    val local: Boolean,
    val playing: Boolean,
    val buffering: Boolean = false,
    val positionMs: Long = 0,
    val asOfMs: Long = 0,
    val durationMs: Long = 0,
    val speed: Double = 1.0,
    val shuffle: Boolean = false,
    val repeat: Repeat = Repeat.OFF,
    val contextUri: String = "",
    val contextTitle: String = "",
    val albumUri: String = "",
    val artistUri: String = "",
    val next: List<Song> = emptyList(),
    val canSeek: Boolean = true,
    val canSkipNext: Boolean = true,
    val canSkipPrev: Boolean = true,
) {
    fun positionAt(now: Long): Long {
        val passed = if (playing && !buffering) ((now - asOfMs).coerceAtLeast(0) * speed).toLong() else 0
        return (positionMs + passed).coerceIn(0, durationMs.coerceAtLeast(0))
    }
}
