package app.mystify.android.core

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonNames

// The shapes that `mystify-core` and `mystify-mobile` write. Names follow in snake case.

@Serializable
data class ImageSource(val url: String, val width: Int? = null, val height: Int? = null)

@Serializable
data class ImageSet(val sources: List<ImageSource> = emptyList()) {
    /** The smallest picture at least [target] wide, or else the largest. */
    fun pick(target: Int): String? {
        fun width(s: ImageSource) = s.width ?: s.height ?: 0
        return (sources.filter { width(it) >= target }.minByOrNull(::width) ?: sources.maxByOrNull(::width))?.url
    }
}

@Serializable
data class Named(val uri: String = "", val name: String = "")

@Serializable
data class Track(
    val uri: String,
    val title: String = "",
    val artists: List<Named> = emptyList(),
    val artistNames: String = "",
    val album: Named? = null,
    val durationMs: Long = 0,
    val art: ImageSet = ImageSet(),
    val playable: Boolean = true,
    val explicit: Boolean = false,
)

@Serializable
data class Card(
    val uri: String,
    val kind: String = "Other",
    val title: String = "",
    val subtitle: String = "",
    val art: ImageSet = ImageSet(),
    val color: Long? = null,
    val round: Boolean = false,
    val track: Track? = null,
)

@Serializable data class Chip(val id: String, val label: String)

@Serializable
data class Section(val uri: String = "", val title: String = "", val subtitle: String = "", val cards: List<Card> = emptyList())

@Serializable
data class Home(val greeting: String = "", val chips: List<Chip> = emptyList(), val sections: List<Section> = emptyList())

@Serializable
@OptIn(ExperimentalSerializationApi::class)
// Snake case also applies to `SerialName`, but not to `JsonNames`.
data class TopResult(@JsonNames("Card") val card: Card? = null, @JsonNames("Track") val track: Track? = null)

@Serializable
data class SearchResults(
    val top: TopResult? = null,
    val tracks: List<Track> = emptyList(),
    val albums: List<Card> = emptyList(),
    val artists: List<Card> = emptyList(),
    val playlists: List<Card> = emptyList(),
) {
    val empty get() = top == null && tracks.isEmpty() && albums.isEmpty() && artists.isEmpty() && playlists.isEmpty()
}

@Serializable
data class LibraryItem(
    val uri: String,
    val kind: String = "Other",
    val name: String = "",
    val subtitle: String = "",
    val art: ImageSet = ImageSet(),
    val pinned: Boolean = false,
    val count: Long? = null,
)

@Serializable data class Library(val items: List<LibraryItem> = emptyList())

@Serializable
data class PlaylistPage(
    val uri: String,
    val title: String = "",
    val description: String = "",
    val owner: String = "",
    val art: ImageSet = ImageSet(),
    val color: Long? = null,
    val tracks: List<Track> = emptyList(),
    val uids: List<String> = emptyList(),
    val totalMs: Long = 0,
)

@Serializable
data class AlbumPage(
    val uri: String,
    val title: String = "",
    val artists: List<Named> = emptyList(),
    val artistNames: String = "",
    val art: ImageSet = ImageSet(),
    val color: Long? = null,
    val tracks: List<Track> = emptyList(),
    val totalMs: Long = 0,
    val year: String = "",
)

@Serializable
data class ArtistPage(
    val uri: String,
    val name: String = "",
    val monthlyListeners: Long = 0,
    val art: ImageSet = ImageSet(),
    val headerArt: ImageSet = ImageSet(),
    val color: Long? = null,
    val topTracks: List<Track> = emptyList(),
    val albums: List<Card> = emptyList(),
    val singles: List<Card> = emptyList(),
)

@Serializable data class Syllable(val start: Int, val startMs: Long, val endMs: Long? = null)

@Serializable
data class LyricLine(val startMs: Long = 0, val endMs: Long? = null, val words: String = "", val syllables: List<Syllable> = emptyList())

@Serializable
data class Lyrics(val syncType: String = "", val lines: List<LyricLine> = emptyList(), val providerDisplayName: String? = null) {
    val synced get() = syncType != "UNSYNCED"
}

@Serializable data class Profile(val displayName: String = "", val username: String = "", val avatar: ImageSet = ImageSet())

@Serializable
data class LoginCode(val deviceCode: String, val userCode: String, val url: String, val expiresIn: Long = 300, val interval: Long = 5)

// Connect

@Serializable
data class Device(
    val id: String,
    val name: String = "",
    val kind: String = "other",
    val model: String = "",
    val active: Boolean = false,
    val volume: Float? = null,
)

@Serializable
data class RemoteSong(
    val uri: String = "",
    val uid: String = "",
    val title: String = "",
    val artist: String = "",
    val image: String = "",
    val queued: Boolean = false,
)

@Serializable
data class RemotePlayer(
    val contextUri: String = "",
    val contextTitle: String = "",
    val song: RemoteSong = RemoteSong(),
    val albumUri: String = "",
    val artistUri: String = "",
    val next: List<RemoteSong> = emptyList(),
    val playing: Boolean = false,
    val buffering: Boolean = false,
    val positionMs: Long = 0,
    val asOfMs: Long = 0,
    val durationMs: Long = 0,
    val speed: Double = 1.0,
    val shuffle: Boolean = false,
    val repeatContext: Boolean = false,
    val repeatTrack: Boolean = false,
    val canSeek: Boolean = true,
    val canSkipNext: Boolean = true,
    val canSkipPrev: Boolean = true,
)

@Serializable
data class ConnectState(
    val revision: Long = -1,
    val connected: Boolean = false,
    val status: String = "off",
    val activeId: String = "",
    val devices: List<Device> = emptyList(),
    val player: RemotePlayer? = null,
)
