package app.mystify.android.ui

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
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
import androidx.compose.ui.graphics.Color

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Drawer(close: () -> Unit, content: @Composable ColumnScope.() -> Unit) = ModalBottomSheet(
    close, containerColor = Sheet, contentColor = White, shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
    sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
) { Column(Modifier.padding(bottom = 16.dp), content = content) }

@Composable
private fun Line(icon: ImageVector, text: String, detail: String = "", tint: Color = White, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).heightIn(min = 56.dp).padding(horizontal = 24.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically,
) {
    Icon(icon, null, tint = tint)
    Column(Modifier.padding(start = 18.dp)) {
        Text(text, color = tint, style = MaterialTheme.typography.titleMedium)
        if (detail.isNotEmpty()) Text(detail, color = Muted, style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun SheetTitle(text: String) = Text(text, Modifier.padding(24.dp, 4.dp, 24.dp, 12.dp).semantics { heading() }, style = MaterialTheme.typography.headlineSmall)

@Composable
fun SongMenu(model: MystifyModel, song: MenuSong, close: () -> Unit, addTo: () -> Unit, open: (String) -> Unit) = Drawer(close) {
    Row(Modifier.padding(24.dp, 0.dp, 24.dp, 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Cover(song.image, Modifier.size(54.dp))
        Column(Modifier.padding(start = 14.dp)) {
            Text(song.title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(song.artist, color = Muted, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
    val liked = model.isSaved(song.uri)
    Line(if (liked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder, if (liked) "Remove from Liked Songs" else "Add to Liked Songs", tint = if (liked) Pink else White) { model.toggleSaved(song.uri); close() }
    Line(Icons.AutoMirrored.Rounded.PlaylistAdd, "Add to a playlist", onClick = addTo)
    Line(Icons.AutoMirrored.Rounded.QueueMusic, "Play next") { model.queue(song.uri, true); close() }
    Line(Icons.Rounded.AddToQueue, "Add to the queue") { model.queue(song.uri, false); close() }
    if (song.albumUri.isNotEmpty()) Line(Icons.Rounded.Album, "Go to the album") { open(song.albumUri) }
    if (song.artistUri.isNotEmpty()) Line(Icons.Rounded.Person, "Go to the artist") { open(song.artistUri) }
}

@Composable
fun PlaylistPicker(model: MystifyModel, song: MenuSong, close: () -> Unit) = Drawer(close) {
    SheetTitle("Add to a playlist")
    Box(Modifier.heightIn(min = 200.dp, max = 460.dp)) {
        Loaded(model.library(), {}) { library ->
            // Spotify refuses songs for the playlists of others.
            val own = library.items.filter { it.kind == "Playlist" && it.subtitle == "You" }
            if (own.isEmpty()) Text("You have no playlists of your own yet.", Modifier.padding(24.dp), Muted)
            else LazyColumn {
                items(own, key = { it.uri }) { p -> SongRow(p.name, p.subtitle, p.art.pick(64), { model.addToPlaylist(p.uri, p.name, song.uri); close() }, Modifier.padding(horizontal = 8.dp)) }
            }
        }
    }
}

@Composable
fun DevicesSheet(model: MystifyModel, connect: ConnectState, close: () -> Unit) = Drawer(close) {
    SheetTitle("Play on")
    val phone = connect.devices.find { model.playback.isThisPhone(it) }
    val nothingElse = connect.devices.none { it.active }
    DeviceLine("This phone", Icons.Rounded.PhoneAndroid, phone?.active == true || nothingElse, if (phone == null) "Starts Spotify in the background" else "") { model.control { moveTo(phone) }; close() }
    connect.devices.filter { it.id != phone?.id }.forEach { d ->
        DeviceLine(d.name, deviceIcon(d.kind), d.active) { model.control { moveTo(d) }; close() }
    }
    val active = connect.devices.find { it.active }
    active?.volume?.let { volume ->
        var level by remember(active.id, volume) { mutableFloatStateOf(volume) }
        Row(Modifier.padding(24.dp, 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.AutoMirrored.Rounded.VolumeUp, null, tint = Muted)
            Slider(level, { level = it }, Modifier.padding(start = 14.dp).semantics { contentDescription = "Volume" }, onValueChangeFinished = { model.control { volume(active, level) } })
        }
    }
}

@Composable
private fun DeviceLine(name: String, icon: ImageVector, active: Boolean, detail: String = "", onClick: () -> Unit) = Line(icon, name, if (active) "Playing here" else detail, if (active) Accent else White, onClick)

@Composable
fun SettingsSheet(model: MystifyModel, close: () -> Unit) = Drawer(close) {
    val context = LocalContext.current
    val version = remember { runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull().orEmpty() }
    Row(Modifier.padding(24.dp, 4.dp, 24.dp, 16.dp), verticalAlignment = Alignment.CenterVertically) {
        Cover(model.profile?.avatar?.pick(120), Modifier.size(56.dp), CircleShape, Icons.Rounded.Person)
        Column(Modifier.padding(start = 16.dp)) {
            Text(model.profile?.displayName?.ifEmpty { null } ?: "Your account", style = MaterialTheme.typography.titleLarge)
            Text("Mystify $version", color = Muted, style = MaterialTheme.typography.bodySmall)
        }
    }
    Text(
        "Songs play through the Spotify app in the background. Mystify is not affiliated with Spotify.",
        Modifier.padding(24.dp, 0.dp, 24.dp, 12.dp), Muted, style = MaterialTheme.typography.bodyMedium,
    )
    Line(Icons.AutoMirrored.Rounded.Logout, "Sign out") { close(); model.signOut() }
}

@Composable
fun SignIn(account: Account.SignedOut, start: () -> Unit, openUrl: (String) -> Boolean, cancel: () -> Unit) = Column(
    Modifier.fillMaxSize().night(null).systemBarsPadding().verticalScroll(rememberScrollState()).padding(32.dp), Arrangement.Center, Alignment.CenterHorizontally,
) {
    Logo(148.dp)
    Spacer(Modifier.height(28.dp))
    Text("Mystify", Modifier.semantics { heading() }, style = MaterialTheme.typography.displaySmall)
    Spacer(Modifier.height(8.dp))
    val code = account.code
    if (code == null) {
        Text("Your Spotify music, in a player that is nice to look at.", color = Muted, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
        Spacer(Modifier.height(32.dp))
        account.problem?.let { Text(words(it), Modifier.padding(bottom = 16.dp), Pink, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyMedium) }
        Button(start, Modifier.fillMaxWidth().widthIn(max = 360.dp).height(54.dp), enabled = !account.busy) {
            if (account.busy) CircularProgressIndicator(Modifier.size(22.dp), Ink, 2.5.dp) else Text("Sign in with Spotify", style = MaterialTheme.typography.titleMedium)
        }
        Spacer(Modifier.height(14.dp))
        Text("You sign in on Spotify’s own page. Mystify never sees your password.", color = Faint, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodySmall)
    } else {
        Text("Confirm this code on Spotify’s page, then come back.", color = Muted, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
        Spacer(Modifier.height(24.dp))
        Text(code.userCode, Modifier.clip(RoundedCornerShape(18.dp)).background(White.copy(alpha = 0.10f)).padding(28.dp, 16.dp), style = MaterialTheme.typography.displaySmall.copy(letterSpacing = 3.sp))
        Spacer(Modifier.height(24.dp))
        Button({ openUrl(code.url) }, Modifier.fillMaxWidth().widthIn(max = 360.dp).height(54.dp)) { Text("Open Spotify’s page", style = MaterialTheme.typography.titleMedium) }
        TextButton(cancel) { Text("Cancel") }
    }
}
