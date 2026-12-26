package app.mystify.android

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import android.os.Looper
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import app.mystify.android.core.*
import app.mystify.android.play.*
import app.mystify.android.ui.MystifyUi
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.captureScreenRoboImage
import java.io.File
import java.time.Duration
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.update
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Walks through the app with invented music and takes a picture of every screen. */
@OptIn(ExperimentalRoborazziApi::class, ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w412dp-h892dp-420dpi", application = android.app.Application::class)
class ScreensTest {
    @get:Rule val rule = createComposeRule()

    private val core = FakeCore()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    private val songs = listOf("Low Sun" to "Nova Vale", "Paper Lanterns" to "Ode & Ember", "Harbour Lights" to "Marlo Finch", "Slow Orbit" to "Nova Vale", "Glass Garden" to "Tessellate", "Night Ferry" to "Ivy Quarter", "Half Remembered Summer Rain" to "The Long Afternoons", "Kites" to "Pell")
    private val lists = listOf("Mornings", "Deep Water", "Tides", "Focus, softly", "Sunday Kitchen", "Night Drive", "Small Rooms", "Long Way Home")

    private fun cover(seed: Int): String {
        val file = File.createTempFile("cover$seed", ".png").apply { deleteOnExit() }
        val b = Bitmap.createBitmap(320, 320, Bitmap.Config.ARGB_8888)
        val c = Canvas(b)
        fun color(shift: Float, v: Float) = android.graphics.Color.HSVToColor(floatArrayOf((seed * 67f + shift) % 360, 0.62f, v))
        c.drawPaint(Paint().apply { shader = LinearGradient(0f, 0f, 320f, 320f, color(300f, 0.95f), color(0f, 0.35f), Shader.TileMode.CLAMP) })
        val p = Paint(Paint.ANTI_ALIAS_FLAG)
        repeat(4) { i -> p.color = color(40f * i, 0.95f); p.alpha = 110; c.drawCircle(70f + 60 * i, 90f + (seed * 53 + i * 71) % 160, 40f + (seed * 31 + i * 23) % 60, p) }
        file.outputStream().use { b.compress(Bitmap.CompressFormat.PNG, 100, it) }
        return "file://${file.path}"
    }

    private val covers = List(8, ::cover)
    private fun art(i: Int) = """{"sources":[{"url":"${covers[i % 8]}","width":320,"height":320}]}"""
    private fun track(i: Int) = """{"uri":"spotify:track:$i","title":"${songs[i].first}","artist_names":"${songs[i].second}","artists":[{"uri":"spotify:artist:a","name":"${songs[i].second}"}],"album":{"uri":"spotify:album:b","name":"Tides"},"duration_ms":214000,"art":${art(i)},"playable":${i != 5},"explicit":${i == 2}}"""
    private fun card(i: Int, kind: String = "Playlist", round: Boolean = false) = """{"uri":"spotify:${kind.lowercase()}:c$i","kind":"$kind","title":"${if (round) songs[i].second else lists[i]}","subtitle":"${if (round) "Artist" else "${songs[i].second} and more"}","art":${art(i + 3)},"round":$round}"""
    private fun <T> many(range: IntRange, f: (Int) -> T) = range.joinToString(",", "[", "]") { f(it).toString() }

    private fun fill() {
        fun page(op: String, text: String) { core.answers[op] = { json.parseToJsonElement(text) } }
        page("start", "true")
        page("profile", """{"display_name":"Ana","username":"ana"}""")
        page("home", """{"greeting":"Good evening","chips":[{"id":"m","label":"Music"},{"id":"p","label":"Podcasts"}],"sections":[{"title":"Listen now","cards":${many(0..7) { card(it) }}},{"title":"Made for you","cards":${many(2..7) { card(it) }}},{"title":"Artists you like","cards":${many(0..5) { card(it, "Artist", true) }}}]}""")
        page("search", """{"top":{"Card":${card(0, "Artist", true)}},"tracks":${many(0..4, ::track)},"albums":${many(1..5) { card(it, "Album") }}}""")
        page("library", """{"items":[{"uri":"spotify:collection:tracks","kind":"LikedSongs","name":"Liked Songs","count":1204,"pinned":true,"art":${art(0)}},${(0..7).joinToString { """{"uri":"spotify:playlist:c$it","kind":"${if (it == 3) "Artist" else "Playlist"}","name":"${lists[it]}","subtitle":"${if (it % 2 == 0) "You" else "Nova Vale"}","art":${art(it + 3)}}""" }}]}""")
        page("playlist", """{"uri":"spotify:playlist:c0","title":"Mornings","owner":"You","art":${art(3)},"tracks":${many(0..7, ::track)},"uids":${many(0..7) { "\"u$it\"" }},"total_ms":1712000}""")
        page("album", """{"uri":"spotify:album:b","title":"Tides","artist_names":"Nova Vale","artists":[{"uri":"spotify:artist:a","name":"Nova Vale"}],"art":${art(2)},"tracks":${many(0..7, ::track)},"total_ms":1712000,"year":"2024"}""")
        page("artist", """{"uri":"spotify:artist:a","name":"Nova Vale","monthly_listeners":1204331,"art":${art(4)},"top_tracks":${many(0..4, ::track)},"albums":${many(1..5) { card(it, "Album") }}}""")
        page("lyrics", """{"sync_type":"LINE_SYNCED","provider_display_name":"Mystify","lines":[{"start_ms":0,"words":"The harbour hums before the day"},{"start_ms":20000,"words":"A window holds the early grey"},{"start_ms":40000,"words":"We fold the maps and leave them there","syllables":[{"start":0,"start_ms":40000},{"start":8,"start_ms":45000},{"start":17,"start_ms":90000}]},{"start_ms":100000,"words":"Salt and light in everything we wear"},{"start_ms":120000,"words":"Low sun, stay"},{"start_ms":140000,"words":"Low sun, carry me away"}]}""")
        core.answers["saved"] = { args -> JsonObject(args.getValue("uris").jsonArray.associate { it.jsonPrimitive.content to JsonPrimitive(it.jsonPrimitive.content.endsWith("0")) }) }
        val now = System.currentTimeMillis()
        core.state.value = ConnectState(
            1, true, "ready", "here", listOf(HERE.copy(active = true, volume = 0.7f), DESK, Device("tv", "Living Room", "tv")),
            RemotePlayer(
                "spotify:playlist:c0", "Mornings", RemoteSong("spotify:track:0", "u0", songs[0].first, songs[0].second, covers[0]), "spotify:album:b", "spotify:artist:a",
                (1..6).map { RemoteSong("spotify:track:$it", "u$it", songs[it].first, songs[it].second, covers[it], it == 1) },
                playing = false, positionMs = 62_000, asOfMs = now, durationMs = 214_000, shuffle = true,
            ),
        )
        core.on = { op, _ -> if (op == "play") core.state.update { it.copy(revision = it.revision + 1, player = it.player!!.copy(playing = true)) } }
    }

    private fun show(): MystifyModel {
        val watch = ConnectWatch(core, scope)
        val playback = Playback(core, FakeLocal(), SpotifyPhone(core, FakeWaker(), watch.state, FakeMemory()), watch.state, scope)
        val model = MystifyModel(Services(core, playback, watch) { emptyList() })
        model.visible(true)
        rule.setContent { MystifyUi(model, { true }, {}) }
        rule.waitForIdle()
        return model
    }

    private fun pass(ms: Long) {
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(ms))
        rule.waitForIdle()
    }

    private fun shot(name: String) {
        // Pictures load on another thread.
        repeat(12) { Thread.sleep(60); pass(100); rule.mainClock.advanceTimeBy(200) }
        // Covers fade in while frames are drawn, and here only a picture draws one.
        repeat(2) { captureScreenRoboImage("build/screens/$name.png"); Thread.sleep(250); pass(250) }
        captureScreenRoboImage("build/screens/$name.png")
    }

    @Test
    fun aWalkThroughTheApp() {
        fill()
        val model = show()
        rule.onNodeWithText("Good evening").assertIsDisplayed()
        shot("1-home")

        rule.onNodeWithText("Library").performClick()
        shot("2-library")
        rule.onAllNodesWithText("Mornings").onFirst().performClick()
        shot("3-playlist")
        rule.onNodeWithContentDescription("More for Low Sun").performClick()
        shot("4-menu")
        rule.onNodeWithText("Go to the artist").performClick()
        shot("5-artist")
        rule.onNodeWithContentDescription("Back").performClick()

        rule.onNodeWithText("Search").performClick()
        rule.onNode(hasSetTextAction()).performTextInput("nova")
        pass(500)
        rule.waitUntil(5_000) { model.results is Load.Ready }
        shot("6-search")

        rule.onNode(hasClickAction() and hasAnyDescendant(hasContentDescription("Next"))).performClick()
        shot("7-player")
        rule.onNodeWithContentDescription("Lyrics").performClick()
        shot("8-lyrics")
        rule.onNodeWithContentDescription("Queue").performClick()
        shot("9-queue")
        rule.onNodeWithText("This phone").performClick()
        shot("10-devices")
    }

    @Test
    fun signingIn() {
        core.answers["start"] = { JsonPrimitive(false) }
        core.answers["login_start"] = { json.parseToJsonElement("""{"device_code":"d","user_code":"K7QX2M","url":"https://spotify.com/pair","expires_in":600,"interval":5}""") }
        core.answers["login_poll"] = { JsonPrimitive("pending") }
        val model = show()
        shot("11-sign-in")
        rule.onNodeWithText("Sign in with Spotify").performClick()
        rule.waitUntil(5_000) { (model.account as? Account.SignedOut)?.code != null }
        rule.onNodeWithText("K7QX2M").assertIsDisplayed()
        shot("12-code")
        model.cancelSignIn()
    }

    @Test
    fun problemsAreSaidInPlainWords() {
        fill()
        core.answers["home"] = { throw Problem("offline") }
        val model = show()
        rule.onNodeWithText("No connection. Check your internet and try again.").assertIsDisplayed()
        shot("13-offline")
        fill()
        rule.onNodeWithText("Try again").performClick()
        rule.onNodeWithText("Good evening").assertIsDisplayed()
        rule.runOnIdle { model.problem = "spotify_asleep" }
        rule.onNodeWithText("Open Spotify").assertIsDisplayed()
        shot("14-asleep")
    }

    @Test
    fun aRevokedLoginLeadsBackToSignIn() {
        fill()
        show()
        core.answers["library"] = { throw Problem("signed_out") }
        rule.onNodeWithText("Library").performClick()
        rule.onNodeWithText("Sign in with Spotify").assertIsDisplayed()
    }
}
