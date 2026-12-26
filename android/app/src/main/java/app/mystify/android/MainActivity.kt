package app.mystify.android

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.browser.customtabs.CustomTabsIntent
import androidx.core.net.toUri
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import app.mystify.android.play.SPOTIFY
import app.mystify.android.ui.MystifyUi

class MainActivity : ComponentActivity() {
    private val services get() = (application as MystifyApp).services
    private val model: MystifyModel by viewModels { viewModelFactory { initializer { MystifyModel(services) } } }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
        setContent { MystifyUi(model, openUrl = ::openUrl, openSpotify = ::openSpotify) }
    }

    override fun onStart() {
        super.onStart()
        model.visible(true)
    }

    override fun onStop() {
        model.visible(false)
        super.onStop()
    }

    private fun openUrl(url: String) = runCatching { CustomTabsIntent.Builder().build().launchUrl(this, url.toUri()) }.isSuccess

    /** Opens Spotify, or its store page when it is missing. */
    private fun openSpotify() {
        val open = packageManager.getLaunchIntentForPackage(SPOTIFY) ?: Intent(Intent.ACTION_VIEW, "market://details?id=$SPOTIFY".toUri())
        runCatching { startActivity(open.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
    }
}
