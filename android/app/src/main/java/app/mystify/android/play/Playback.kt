package app.mystify.android.play

import app.mystify.android.core.ConnectState
import app.mystify.android.core.Core
import app.mystify.android.core.Device
import app.mystify.android.core.Problem
import app.mystify.android.core.RemoteSong
import app.mystify.android.core.Track
import app.mystify.android.core.get
import app.mystify.android.core.run
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** Plays files of this phone. */
interface LocalPlayer {
    val now: StateFlow<Now?>
    fun play(songs: List<LocalSong>, index: Int, shuffle: Boolean)
    fun setPaused(paused: Boolean)
    fun seek(ms: Long)
    fun next()
    fun previous()
    fun skipTo(uri: String)
    fun setShuffle(on: Boolean)
    fun setRepeat(mode: Repeat)
}

/** One player for the interface over Spotify Connect and the files of this phone. */
class Playback(
    private val core: Core,
    private val local: LocalPlayer,
    private val phone: SpotifyPhone,
    val connect: StateFlow<ConnectState>,
    private val scope: CoroutineScope,
) {
    /** Connect often sends only the address of a song. The rest is looked up here. */
    private val known = MutableStateFlow<Map<String, Track>>(emptyMap())
    private val asked = mutableSetOf<String>()
    private val lastLocal = MutableStateFlow(false)
    private var picked: String? = null
    private var letGo: Job? = null

    /** True from a tap on a song until Spotify plays it. Waking Spotify takes a few seconds. */
    val starting = MutableStateFlow(false)

    private val remote: Flow<Now?> = combine(connect, known) { state, known -> remoteNow(state, known) }

    val now: StateFlow<Now?> = combine(local.now, remote, lastLocal) { l, r, lastLocal ->
        when {
            l?.playing == true -> l
            r?.playing == true -> r
            lastLocal -> l ?: r
            else -> r ?: l
        }
    }.stateIn(scope, SharingStarted.Eagerly, null)

    init {
        scope.launch {
            connect.map { s -> s.player?.let { p -> (listOf(p.song) + p.next.take(20)).filter { it.title.isEmpty() }.map { it.uri } }.orEmpty() }
                .distinctUntilChanged().filter { it.isNotEmpty() }.collect(::lookUp)
        }
    }

    private suspend fun lookUp(uris: List<String>) {
        val new = uris.filter { it.startsWith("spotify:track:") && asked.add(it) }
        if (new.isEmpty()) return
        try {
            val tracks = core.get<List<Track>>("tracks", "uris" to new)
            known.update { it + tracks.associateBy(Track::uri) }
        } catch (_: Problem) {
            asked -= new.toSet()
        }
    }

    suspend fun play(context: String = "", track: String = "", uid: String = "", shuffle: Boolean? = null) = begin {
        val args = arrayOf("context" to context, "track" to track, "uid" to uid, "shuffle" to shuffle)
        onTarget { target -> core.run("play", "target" to target, *args) }
    }

    fun playLocal(songs: List<LocalSong>, index: Int, shuffle: Boolean = false) {
        lastLocal.value = true
        if (connect.value.player?.playing == true) scope.launch { quietly { core.run("pause") } }
        local.play(songs, index, shuffle)
    }

    suspend fun toggle() {
        val n = now.value ?: return
        when {
            n.local -> {
                if (!n.playing && connect.value.player?.playing == true) quietly { core.run("pause") }
                local.setPaused(n.playing)
            }
            n.playing -> core.run("pause")
            else -> begin { onTarget { target -> core.run("transfer", "target" to target, "on" to true) } }
        }
    }

    suspend fun next() = either({ local.next() }) { core.run("next") }

    /** Starts the song over, unless it has just begun. */
    suspend fun previous() {
        val n = now.value ?: return
        if (n.positionAt(System.currentTimeMillis()) > 3_000 || !n.canSkipPrev) seek(0)
        else either({ local.previous() }) { core.run("previous") }
    }

    suspend fun seek(ms: Long) = either({ local.seek(ms) }) { core.run("seek", "ms" to ms) }

    suspend fun skipTo(song: Song) =
        either({ local.skipTo(song.uri) }) { core.run("skip_to", "uri" to song.uri, "uid" to song.uid) }

    suspend fun toggleShuffle() {
        val on = !(now.value ?: return).shuffle
        either({ local.setShuffle(on) }) { core.run("shuffle", "on" to on) }
    }

    suspend fun cycleRepeat() {
        val mode = Repeat.entries[((now.value ?: return).repeat.ordinal + 1) % 3]
        either({ local.setRepeat(mode) }) {
            core.run("repeat", "mode" to mode.name.lowercase())
        }
    }

    /** Adds to the queue of the playing device. With nothing playing, the song just starts. */
    suspend fun queue(uri: String, next: Boolean) {
        if (connect.value.activeId.isEmpty()) play(track = uri) else core.run("queue", "uri" to uri, "next" to next)
    }

    /** Moves playback to [device], or to this phone when it is null. */
    suspend fun moveTo(device: Device?) {
        val id = (device ?: begin { try { phone.ready() } finally { letGoLater() } }).id
        picked = id
        if (connect.value.player != null) core.run("transfer", "target" to id)
    }

    suspend fun volume(device: Device, volume: Float) = core.run("volume", "target" to device.id, "volume" to volume)

    fun isThisPhone(device: Device) = phone.find()?.id == device.id

    fun thisPhoneIs(device: Device) = phone.remember(device)

    private suspend inline fun either(local: () -> Unit, spotify: () -> Unit) = if (now.value?.local == true) local() else spotify()

    private suspend fun <T> begin(work: suspend () -> T): T {
        starting.value = true
        try {
            return work()
        } finally {
            starting.value = false
        }
    }

    /**
     * Runs [command] for the device that should play: the one that plays now, the one the listener
     * picked, or else this phone. If the phone does not start to play, Spotify is woken once more.
     */
    private suspend fun onTarget(command: suspend (String) -> Unit) {
        lastLocal.value = false
        local.setPaused(true)
        val state = withTimeoutOrNull(CONNECT_MS) { connect.first { it.connected || it.status == "signed_out" } }
        if (state?.connected != true) throw Problem(if (state?.status == "signed_out") "signed_out" else "offline")
        val other = state.devices.find { it.active && state.player?.playing == true } ?: state.devices.find { it.id == picked }
        val thisPhone = phone.find(state.devices)
        if (other != null && other.id != thisPhone?.id) return command(other.id)

        try {
            var target = phone.ready()
            if (attempt(target, command)) return
            target = phone.ready(asleep = true)
            if (!attempt(target, command)) throw Problem("spotify_asleep")
        } finally {
            letGoLater()
        }
    }

    private fun letGoLater() {
        letGo?.cancel()
        letGo = scope.launch {
            delay(RELEASE_MS)
            phone.release()
        }
    }

    /** Whether [target] took the command and plays. */
    private suspend fun attempt(target: Device, command: suspend (String) -> Unit): Boolean {
        try {
            command(target.id)
        } catch (e: Problem) {
            if (e.label in listOf("device_gone", "failed", "no_device")) return false
            throw e
        }
        // The state shows some commands before they happened, so ask Spotify how it really is.
        delay(CONFIRM_MS)
        quietly { core.run("refresh") }
        return withTimeoutOrNull(START_MS) { connect.first { it.activeId == target.id && it.player?.playing == true } } != null
    }

    private suspend fun quietly(work: suspend () -> Unit) = try {
        work()
    } catch (_: Problem) {
    }

    private companion object {
        const val CONNECT_MS = 12_000L
        const val CONFIRM_MS = 800L
        const val START_MS = 6_000L
        const val RELEASE_MS = 30_000L
    }
}

private fun remoteNow(state: ConnectState, known: Map<String, Track>): Now? {
    val p = state.player ?: return null
    fun song(s: RemoteSong): Song {
        val t = known[s.uri]
        return Song(s.uri, s.title.ifEmpty { t?.title.orEmpty() }, s.artist.ifEmpty { t?.artistNames.orEmpty() }, s.image.ifEmpty { t?.art?.pick(300) }, s.uid, s.queued)
    }
    val t = known[p.song.uri]
    return Now(
        song = song(p.song),
        local = false,
        playing = p.playing,
        buffering = p.buffering,
        positionMs = p.positionMs,
        asOfMs = p.asOfMs,
        durationMs = p.durationMs.takeIf { it > 0 } ?: t?.durationMs ?: 0,
        speed = p.speed,
        shuffle = p.shuffle,
        repeat = if (p.repeatTrack) Repeat.TRACK else if (p.repeatContext) Repeat.CONTEXT else Repeat.OFF,
        contextUri = p.contextUri,
        contextTitle = p.contextTitle,
        albumUri = p.albumUri.ifEmpty { t?.album?.uri.orEmpty() },
        artistUri = p.artistUri.ifEmpty { t?.artists?.firstOrNull()?.uri.orEmpty() },
        next = p.next.map(::song),
        canSeek = p.canSeek,
        canSkipNext = p.canSkipNext,
        canSkipPrev = p.canSkipPrev,
    )
}
