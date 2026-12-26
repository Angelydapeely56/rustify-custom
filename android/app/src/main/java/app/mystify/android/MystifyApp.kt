package app.mystify.android

import android.app.Application
import android.content.Context
import android.os.Build
import android.provider.Settings
import androidx.core.content.edit
import app.mystify.android.core.ConnectState
import app.mystify.android.core.Core
import app.mystify.android.core.NativeCore
import app.mystify.android.core.Problem
import app.mystify.android.core.run
import app.mystify.android.play.LocalSong
import app.mystify.android.play.PhoneMemory
import app.mystify.android.play.Playback
import app.mystify.android.play.ServiceLocalPlayer
import app.mystify.android.play.SpotifyPhone
import app.mystify.android.play.SpotifyWaker
import app.mystify.android.play.findLocalSongs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

class MystifyApp : Application() {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    lateinit var services: Services
        private set

    override fun onCreate() {
        super.onCreate()
        val core = NativeCore(this, scope)
        val watch = ConnectWatch(core, scope)
        val phone = SpotifyPhone(core, SpotifyWaker(this), watch.state, StoredPhone(this))
        val playback = Playback(core, ServiceLocalPlayer(this), phone, watch.state, scope)
        services = Services(core, playback, watch) { findLocalSongs(this) }
    }
}

/** What the interface needs. Tests pass invented ones. */
class Services(val core: Core, val playback: Playback, val watch: ConnectWatch, val localSongs: suspend () -> List<LocalSong>)

/** Follows Spotify Connect while the app is on screen. Spotify's own notification covers the rest. */
class ConnectWatch(private val core: Core, private val scope: CoroutineScope) {
    val state = MutableStateFlow(ConnectState())
    private var following: Job? = null
    private var leaving: Job? = null

    fun start() {
        leaving?.cancel()
        if (following?.isActive == true) return
        following = scope.launch {
            try {
                core.run("connect", "on" to true)
                while (isActive) state.value = core.awaitState(state.value.revision, 20_000) ?: break
            } catch (_: Problem) {
            }
        }
    }

    /** Waits a little: a song that was just tapped still has to reach Spotify. */
    fun stop() {
        leaving?.cancel()
        leaving = scope.launch {
            delay(20_000)
            following?.cancel()
            try {
                core.run("connect", "on" to false)
            } catch (_: Problem) {
            }
        }
    }

    fun forget() {
        following?.cancel()
        following = null
        state.value = ConnectState()
    }
}

private class StoredPhone(context: Context) : PhoneMemory {
    private val prefs = context.getSharedPreferences("phone", Context.MODE_PRIVATE)
    override val names = listOfNotNull(
        Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME),
        Build.MODEL,
        "${Build.MANUFACTURER} ${Build.MODEL}",
    )
    override var deviceId: String?
        get() = prefs.getString("device", null)
        set(id) = prefs.edit { putString("device", id) }
}
