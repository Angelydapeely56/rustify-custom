package app.mystify.android.ui

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.*
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.*
import androidx.compose.ui.text.style.*
import androidx.compose.ui.unit.*
import app.mystify.android.*
import app.mystify.android.core.*
import app.mystify.android.play.*
import androidx.activity.compose.BackHandler
import androidx.compose.ui.graphics.Color
import androidx.lifecycle.compose.collectAsStateWithLifecycle

/** What is open above the pages. */
private sealed interface Over {
    data class Menu(val song: MenuSong) : Over
    data class AddTo(val song: MenuSong) : Over
    data object Devices : Over
    data object Settings : Over
}

@Composable
fun MystifyUi(model: MystifyModel, openUrl: (String) -> Boolean, openSpotify: () -> Unit) = MystifyTheme {
    CompositionLocalProvider(LocalContentColor provides White) {
        when (val account = model.account) {
            Account.Checking -> Box(Modifier.fillMaxSize().night(null))
            is Account.SignedOut -> SignIn(account, { model.signIn(openUrl) }, openUrl, model::cancelSignIn)
            Account.SignedIn -> Main(model, openSpotify)
        }
    }
}

@Composable
private fun Main(model: MystifyModel, openSpotify: () -> Unit) {
    val now by model.playback.now.collectAsStateWithLifecycle()
    val starting by model.playback.starting.collectAsStateWithLifecycle()
    val connect by model.playback.connect.collectAsStateWithLifecycle()
    var over by remember { mutableStateOf<Over?>(null) }
    var player by remember { mutableStateOf(false) }
    val notes = remember { SnackbarHostState() }
    val glow = coverColor(now?.song?.image)
    val menu = { song: MenuSong -> model.menuOpened(song.uri); over = Over.Menu(song) }

    BackHandler(model.canGoBack && !player) { model.back() }
    LaunchedEffect(model.note) {
        val note = model.note ?: return@LaunchedEffect
        model.note = null
        notes.showSnackbar(note)
    }
    // These need an answer from the listener and get a dialog. The others only need to be read.
    val asking = model.problem?.takeIf { it in listOf("spotify_missing", "spotify_asleep", "which_phone") }
    LaunchedEffect(model.problem) {
        val problem = model.problem ?: return@LaunchedEffect
        if (asking == null) {
            model.problem = null
            notes.showSnackbar(words(problem))
        }
    }

    GlassStage(
        behind = {
            Box(Modifier.fillMaxSize().night(glow)) {
                AnimatedContent(
                    model.stack.last(),
                    transitionSpec = { (fadeIn(tween(220)) + scaleIn(tween(220), 0.985f)) togetherWith fadeOut(tween(110)) },
                    label = "page",
                ) { route -> PageContent(model, route, now, menu) { over = Over.Settings } }
                // Calms the page where the bars float.
                Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(210.dp).background(Brush.verticalGradient(listOf(Color.Transparent, Bottom.copy(alpha = 0.92f)))))
            }
        },
        glass = {
            if (model.stack.size > 1) Box(Modifier.statusBarsPadding().padding(12.dp, 6.dp).glass(CircleShape, depth = 12.dp)) {
                RoundButton(Icons.AutoMirrored.Rounded.ArrowBack, "Back", model::back)
            }
            Column(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(horizontal = 12.dp).padding(bottom = 8.dp).widthIn(max = 560.dp), Arrangement.spacedBy(8.dp)) {
                SnackbarHost(notes) { Snackbar(it, containerColor = Color(0xFF2F2A4C), contentColor = White, shape = RoundedCornerShape(16.dp)) }
                AnimatedVisibility(now != null, enter = fadeIn() + slideInVertically { it }, exit = fadeOut() + slideOutVertically { it }) {
                    now?.let { MiniPlayer(it, starting, { player = true }, { model.control { toggle() } }, { model.control { next() } }) }
                }
                TabBar(model.tab, model::select)
            }
        },
    )

    now?.let { n ->
        AnimatedVisibility(player, enter = slideInVertically(spring(0.9f, 380f)) { it }, exit = slideOutVertically(tween(240)) { it }) {
            BackHandler { player = false }
            PlayerScreen(
                model, n, starting, glow, connect,
                close = { player = false }, menu = { menu(model.menuOf(n)) }, devices = { over = Over.Devices },
                open = { player = false; model.openUri(it) },
            )
        }
    }

    when (val o = over) {
        is Over.Menu -> SongMenu(model, o.song, { over = null }, { over = Over.AddTo(o.song) }) { over = null; player = false; model.openUri(it) }
        is Over.AddTo -> PlaylistPicker(model, o.song) { over = null }
        Over.Devices -> DevicesSheet(model, connect) { over = null }
        Over.Settings -> SettingsSheet(model) { over = null }
        null -> {}
    }
    when (asking) {
        "which_phone" -> WhichPhone(model, connect) { model.problem = null }
        "spotify_missing" -> Ask("Mystify needs Spotify", "Spotify plays the songs in the background. Install it and sign in once. After that you only need Mystify.", "Get Spotify", openSpotify) { model.problem = null }
        "spotify_asleep" -> Ask("Spotify didn’t start", "Android kept Spotify from starting in the background. Open it once, then come back and choose your song again.", "Open Spotify", openSpotify) { model.problem = null }
    }
}

@Composable
private fun Ask(title: String, text: String, action: String, onAction: () -> Unit, close: () -> Unit) = AlertDialog(
    close, { TextButton({ close(); onAction() }) { Text(action) } }, dismissButton = { TextButton(close) { Text("Not now") } },
    title = { Text(title, style = MaterialTheme.typography.headlineSmall) }, text = { Text(text, style = MaterialTheme.typography.bodyLarge) }, containerColor = Sheet,
)

@Composable
private fun WhichPhone(model: MystifyModel, connect: ConnectState, close: () -> Unit) = AlertDialog(
    close, {}, dismissButton = { TextButton(close) { Text("Not now") } }, containerColor = Sheet,
    title = { Text("Which one is this phone?", style = MaterialTheme.typography.headlineSmall) },
    text = {
        Column {
            Text("Mystify plays on the one you choose and remembers it.", style = MaterialTheme.typography.bodyLarge)
            Spacer(Modifier.height(8.dp))
            connect.devices.filter { it.kind == "phone" || it.kind == "tablet" }.forEach { d ->
                TextButton({ model.playback.thisPhoneIs(d); close(); model.note = "Choose your song again" }) { Text(d.name) }
            }
        }
    },
)

private val tabs = listOf(Triple(Tab.HOME, "Home", Icons.Rounded.Home), Triple(Tab.SEARCH, "Search", Icons.Rounded.Search), Triple(Tab.LIBRARY, "Library", Icons.Rounded.LibraryMusic))

@Composable
private fun TabBar(selected: Tab, select: (Tab) -> Unit) = Row(Modifier.fillMaxWidth().glass(CircleShape).height(64.dp).padding(5.dp).selectableGroup()) {
    tabs.forEach { (tab, label, icon) ->
        val on = tab == selected
        val back by animateColorAsState(if (on) White.copy(alpha = 0.16f) else Color.Transparent, label = "tab")
        val tint by animateColorAsState(if (on) White else Muted, label = "tab")
        Column(
            Modifier.weight(1f).fillMaxHeight().clip(CircleShape).background(back).selectable(on, role = Role.Tab) { select(tab) },
            Arrangement.Center, Alignment.CenterHorizontally,
        ) {
            Icon(icon, null, Modifier.size(24.dp), tint)
            Text(label, color = tint, style = MaterialTheme.typography.labelSmall)
        }
    }
}

@Composable
private fun MiniPlayer(now: Now, starting: Boolean, open: () -> Unit, toggle: () -> Unit, next: () -> Unit) {
    val shape = RoundedCornerShape(22.dp)
    val position by position(now)
    Box(Modifier.fillMaxWidth().glass(shape).clip(shape).clickable(onClickLabel = "Open the player", onClick = open)) {
        Row(Modifier.height(64.dp).padding(start = 9.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Cover(now.song.image, Modifier.size(46.dp), RoundedCornerShape(12.dp))
            Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                Text(now.song.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(now.song.artist, color = Muted, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (starting) Box(Modifier.size(48.dp), Alignment.Center) { CircularProgressIndicator(Modifier.size(22.dp), White, 2.5.dp) }
            else RoundButton(if (now.playing) Icons.Rounded.Pause else Icons.Rounded.PlayArrow, if (now.playing) "Pause" else "Play", toggle, size = 30.dp)
            RoundButton(Icons.Rounded.SkipNext, "Next", next, enabled = now.canSkipNext)
        }
        val done = if (now.durationMs > 0) position / now.durationMs.toFloat() else 0f
        Box(Modifier.align(Alignment.BottomStart).padding(horizontal = 20.dp).fillMaxWidth().height(2.dp).drawBehind {
            drawRect(White.copy(alpha = 0.14f))
            drawRect(Accent, size = size.copy(width = size.width * done))
        })
    }
}

/** The position in the song, several times a second while it plays. */
@Composable
fun position(now: Now): State<Long> = produceState(now.positionAt(System.currentTimeMillis()), now) {
    while (true) {
        value = now.positionAt(System.currentTimeMillis())
        if (!now.playing) break
        kotlinx.coroutines.delay(100)
    }
}
