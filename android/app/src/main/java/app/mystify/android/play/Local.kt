package app.mystify.android.play

import android.app.PendingIntent
import android.content.ComponentName
import android.content.ContentUris
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.MediaStore
import androidx.core.content.ContextCompat
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaController
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionToken
import app.mystify.android.MainActivity
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext

data class LocalSong(val uri: String, val title: String, val artist: String, val album: String, val durationMs: Long, val image: String)

/** The music files that Android knows about. */
suspend fun findLocalSongs(context: Context): List<LocalSong> = withContext(Dispatchers.IO) {
    val m = MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
    val columns = arrayOf(
        MediaStore.Audio.Media._ID, MediaStore.Audio.Media.TITLE, MediaStore.Audio.Media.ARTIST,
        MediaStore.Audio.Media.ALBUM, MediaStore.Audio.Media.ALBUM_ID, MediaStore.Audio.Media.DURATION,
    )
    val songs = mutableListOf<LocalSong>()
    context.contentResolver.query(m, columns, "${MediaStore.Audio.Media.IS_MUSIC} != 0", null, "${MediaStore.Audio.Media.TITLE} COLLATE NOCASE")?.use { c ->
        while (c.moveToNext()) {
            fun name(i: Int) = c.getString(i)?.takeIf { it != MediaStore.UNKNOWN_STRING }.orEmpty()
            songs += LocalSong(
                uri = ContentUris.withAppendedId(m, c.getLong(0)).toString(),
                title = name(1),
                artist = name(2),
                album = name(3),
                durationMs = c.getLong(5),
                image = ContentUris.withAppendedId(Uri.parse("content://media/external/audio/albumart"), c.getLong(4)).toString(),
            )
        }
    }
    songs
}

/** Keeps files playing while the app is not on screen, with controls on the lock screen. */
class LocalPlayerService : MediaSessionService() {
    private var session: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        val player = ExoPlayer.Builder(this)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(), true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_LOCAL)
            .build()
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        session = MediaSession.Builder(this, player).setSessionActivity(open).setCallback(Guard()).build()
    }

    /** Android needs this service to be open to others. They may control it, but only play music files. */
    private inner class Guard : MediaSession.Callback {
        override fun onConnect(session: MediaSession, controller: MediaSession.ControllerInfo): MediaSession.ConnectionResult =
            if (controller.packageName == packageName || controller.isTrusted) super.onConnect(session, controller)
            else MediaSession.ConnectionResult.reject()

        // An item loses its address on the way here, so its id carries it.
        override fun onAddMediaItems(
            mediaSession: MediaSession, controller: MediaSession.ControllerInfo, mediaItems: List<MediaItem>,
        ): ListenableFuture<List<MediaItem>> = Futures.immediateFuture(
            mediaItems.filter { it.mediaId.startsWith("content://media/") }.map { it.buildUpon().setUri(it.mediaId).build() },
        )
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo) = session

    override fun onDestroy() {
        session?.run {
            player.release()
            release()
        }
        session = null
        super.onDestroy()
    }
}

/** Talks to [LocalPlayerService]. Connects with the first file that is played. Main thread only. */
class ServiceLocalPlayer(private val context: Context) : LocalPlayer {
    override val now = MutableStateFlow<Now?>(null)
    private var controller: MediaController? = null
    private var connecting = false
    private val waiting = mutableListOf<(MediaController) -> Unit>()

    private fun with(work: (MediaController) -> Unit) {
        controller?.let { return work(it) }
        waiting += work
        if (connecting) return
        connecting = true
        val future = MediaController.Builder(context, SessionToken(context, ComponentName(context, LocalPlayerService::class.java))).buildAsync()
        future.addListener({
            connecting = false
            val c = runCatching { future.get() }.getOrNull()
            controller = c
            c?.addListener(object : Player.Listener {
                override fun onEvents(player: Player, events: Player.Events) = publish(player)
            })
            val work = waiting.toList()
            waiting.clear()
            c?.let { work.forEach { w -> w(it) } }
        }, ContextCompat.getMainExecutor(context))
    }

    private fun publish(p: Player) {
        fun song(item: MediaItem) = Song(
            item.mediaId, item.mediaMetadata.title?.toString().orEmpty(), item.mediaMetadata.artist?.toString().orEmpty(),
            item.mediaMetadata.artworkUri?.toString(),
        )
        val item = p.currentMediaItem
        if (item == null || p.playbackState == Player.STATE_IDLE) {
            now.value = null
            return
        }
        val next = buildList {
            var i = p.currentMediaItemIndex
            while (size < 50) {
                i = p.currentTimeline.getNextWindowIndex(i, Player.REPEAT_MODE_OFF, p.shuffleModeEnabled)
                if (i == C.INDEX_UNSET) break
                add(song(p.getMediaItemAt(i)))
            }
        }
        now.value = Now(
            song = song(item),
            local = true,
            playing = p.playWhenReady && p.playbackState != Player.STATE_ENDED,
            buffering = p.playbackState == Player.STATE_BUFFERING,
            positionMs = p.currentPosition,
            asOfMs = System.currentTimeMillis(),
            durationMs = p.duration.takeIf { it != C.TIME_UNSET } ?: 0,
            shuffle = p.shuffleModeEnabled,
            repeat = when (p.repeatMode) {
                Player.REPEAT_MODE_ONE -> Repeat.TRACK
                Player.REPEAT_MODE_ALL -> Repeat.CONTEXT
                else -> Repeat.OFF
            },
            contextTitle = item.mediaMetadata.albumTitle?.toString().orEmpty(),
            next = next,
        )
    }

    override fun play(songs: List<LocalSong>, index: Int, shuffle: Boolean) = with { c ->
        c.shuffleModeEnabled = shuffle
        c.setMediaItems(songs.map(::mediaItem), index, 0)
        c.prepare()
        c.play()
    }

    private fun mediaItem(s: LocalSong) = MediaItem.Builder().setMediaId(s.uri).setUri(s.uri).setMediaMetadata(
        MediaMetadata.Builder().setTitle(s.title).setArtist(s.artist).setAlbumTitle(s.album).setArtworkUri(Uri.parse(s.image)).build(),
    ).build()

    override fun setPaused(paused: Boolean) {
        val c = controller ?: return
        if (paused) c.pause() else {
            if (c.playbackState == Player.STATE_ENDED) c.seekToDefaultPosition(0)
            c.play()
        }
    }

    override fun seek(ms: Long) { controller?.seekTo(ms) }
    override fun next() { controller?.seekToNextMediaItem() }
    override fun previous() { controller?.seekToPreviousMediaItem() }
    override fun setShuffle(on: Boolean) { controller?.shuffleModeEnabled = on }
    override fun setRepeat(mode: Repeat) {
        controller?.repeatMode = when (mode) {
            Repeat.OFF -> Player.REPEAT_MODE_OFF
            Repeat.CONTEXT -> Player.REPEAT_MODE_ALL
            Repeat.TRACK -> Player.REPEAT_MODE_ONE
        }
    }

    override fun skipTo(uri: String) {
        val c = controller ?: return
        (0 until c.mediaItemCount).firstOrNull { c.getMediaItemAt(it).mediaId == uri }?.let { c.seekToDefaultPosition(it) }
    }
}
