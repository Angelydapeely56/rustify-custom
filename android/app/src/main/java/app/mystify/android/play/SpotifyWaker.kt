package app.mystify.android.play

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.content.pm.PackageManager
import android.media.browse.MediaBrowser
import android.media.session.MediaController
import android.os.IBinder
import android.service.media.MediaBrowserService
import android.view.KeyEvent
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

const val SPOTIFY = "com.spotify.music"

/** Gets the Spotify app to run without showing it. */
interface Waker {
    val installed: Boolean

    /** Starts Spotify's process by holding on to its media service. Shows and plays nothing. */
    suspend fun hold()

    /** Presses "play" for Spotify, as a headset button would. It may go on with its last song. */
    suspend fun press()

    /** Lets go. Spotify keeps itself running while it plays. */
    suspend fun release()
}

class SpotifyWaker(private val context: Context) : Waker {
    private var link: ServiceConnection? = null
    private var browser: MediaBrowser? = null

    override val installed
        get() = try {
            context.packageManager.getApplicationInfo(SPOTIFY, 0).enabled
        } catch (_: PackageManager.NameNotFoundException) {
            false
        }

    override suspend fun hold() = withContext(Dispatchers.Main) {
        if (link != null) return@withContext
        val intent = Intent(MediaBrowserService.SERVICE_INTERFACE).setPackage(SPOTIFY)
        val info = context.packageManager.queryIntentServices(intent, 0).firstOrNull()?.serviceInfo ?: return@withContext
        val service = ComponentName(info.packageName, info.name)
        // Spotify can turn an unknown browser away. This connection keeps its process alive anyway.
        val connection = object : ServiceConnection {
            override fun onServiceConnected(name: ComponentName, binder: IBinder) = Unit
            override fun onServiceDisconnected(name: ComponentName) = Unit
        }
        try {
            context.bindService(Intent(intent).setComponent(service), connection, Context.BIND_AUTO_CREATE or Context.BIND_IMPORTANT)
            link = connection
            browser = MediaBrowser(context, service, object : MediaBrowser.ConnectionCallback() {}, null).apply { connect() }
        } catch (_: SecurityException) {
            context.unbindService(connection)
            link = null
        }
    }

    override suspend fun press() = withContext(Dispatchers.Main) {
        val session = browser?.takeIf { it.isConnected }?.sessionToken
        if (session != null) {
            MediaController(context, session).transportControls.play()
            return@withContext
        }
        val intent = Intent(Intent.ACTION_MEDIA_BUTTON).setPackage(SPOTIFY)
        val receiver = context.packageManager.queryBroadcastReceivers(intent, 0).firstOrNull()?.activityInfo ?: return@withContext
        for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
            context.sendBroadcast(
                Intent(intent)
                    .setComponent(ComponentName(receiver.packageName, receiver.name))
                    .addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
                    .putExtra(Intent.EXTRA_KEY_EVENT, KeyEvent(action, KeyEvent.KEYCODE_MEDIA_PLAY)),
            )
        }
    }

    override suspend fun release() = withContext(Dispatchers.Main) {
        browser?.disconnect()
        browser = null
        link?.let(context::unbindService)
        link = null
    }
}
