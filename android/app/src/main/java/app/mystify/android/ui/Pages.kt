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
import android.Manifest
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.ImeAction
import androidx.core.content.ContextCompat

/** Room for the bars that float above every page. */
@Composable
private fun pagePadding() = PaddingValues(
    top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + 8.dp,
    bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() + 168.dp,
)

@Composable
fun PageContent(model: MystifyModel, route: Route, now: Now?, menu: (MenuSong) -> Unit, settings: () -> Unit) = when (route) {
    is Route.Root -> when (route.tab) {
        Tab.HOME -> HomePage(model, now, settings)
        Tab.SEARCH -> SearchPage(model, now, menu)
        Tab.LIBRARY -> LibraryPage(model, "", "Library", now)
    }
    is Route.Folder -> LibraryPage(model, route.uri, route.title, now)
    is Route.Page -> when {
        route.uri == LOCAL -> LocalPage(model, now)
        route.uri.startsWith("spotify:artist:") -> ArtistView(model, route.uri, now, menu)
        else -> CollectionView(model, route.uri, now, menu)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Refreshable(model: MystifyModel, content: @Composable BoxScope.() -> Unit) =
    PullToRefreshBox(model.refreshing, model::refresh, Modifier.fillMaxSize(), content = content)

private fun MystifyModel.openCard(card: Card) = when {
    card.track != null -> play(track = card.track)
    card.uri.startsWith("spotify:track:") -> play(track = Track(card.uri))
    else -> openUri(card.uri, card.title)
}

@Composable
private fun HomePage(model: MystifyModel, now: Now?, settings: () -> Unit) = Refreshable(model) {
    Loaded(model.home(), model::retry) { home ->
        // Spotify leaves the shortcuts without a title, and the core calls them this.
        val shortcuts = home.sections.firstOrNull()?.takeIf { it.title == "Listen now" }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = pagePadding()) {
            item {
                Row(Modifier.padding(start = 16.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(home.greeting, Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
                    IconButton(settings, Modifier.size(48.dp).semantics { contentDescription = "Account and settings" }) {
                        Cover(model.profile?.avatar?.pick(64), Modifier.size(34.dp), CircleShape, Icons.Rounded.Person)
                    }
                }
            }
            if (home.chips.isNotEmpty()) item { Pills(listOf("" to "All") + home.chips.map { it.id to it.label }, model.facet, model::chooseFacet) }
            shortcuts?.let { section ->
                items(section.cards.take(8).chunked(2)) { pair ->
                    Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), Arrangement.spacedBy(8.dp)) {
                        pair.forEach { card -> Shortcut(card, now, Modifier.weight(1f)) { model.openCard(card) } }
                        if (pair.size == 1) Spacer(Modifier.weight(1f))
                    }
                }
            }
            items(if (shortcuts == null) home.sections else home.sections.drop(1)) { section ->
                Shelf(section.title, section.cards, model)
            }
        }
    }
}

@Composable
private fun Shortcut(card: Card, now: Now?, modifier: Modifier, onClick: () -> Unit) {
    val current = now?.contextUri == card.uri || now?.song?.uri == card.uri
    Row(
        modifier.height(58.dp).clip(RoundedCornerShape(12.dp)).background(White.copy(alpha = 0.09f)).clickable(role = Role.Button, onClick = onClick),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(card.art.pick(120), Modifier.padding(4.dp).size(50.dp), if (card.round) CircleShape else RoundedCornerShape(9.dp))
        Text(card.title, Modifier.weight(1f).padding(horizontal = 6.dp), if (current) Accent else White, style = MaterialTheme.typography.labelLarge, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (current) Bars(now?.playing == true, Modifier.padding(end = 10.dp))
    }
}

@Composable
private fun Shelf(title: String, cards: List<Card>, model: MystifyModel) = Column {
    Heading(title)
    LazyRow(contentPadding = PaddingValues(horizontal = 10.dp)) {
        items(cards) { c -> CardTile(c.title, c.subtitle, c.art.pick(300), c.round, { model.openCard(c) }) }
    }
}

@Composable
private fun SearchPage(model: MystifyModel, now: Now?, menu: (MenuSong) -> Unit) = Column(Modifier.fillMaxSize().padding(top = pagePadding().calculateTopPadding()).imePadding()) {
    val focus = LocalFocusManager.current
    Text("Search", Modifier.padding(start = 16.dp, bottom = 10.dp, top = 8.dp).semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
    BasicTextField(
        model.query, model::search, Modifier.fillMaxWidth().padding(horizontal = 16.dp), singleLine = true,
        textStyle = MaterialTheme.typography.bodyLarge.copy(color = White), cursorBrush = SolidColor(Accent),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search), keyboardActions = KeyboardActions { focus.clearFocus() },
    ) { field ->
        Row(
            Modifier.fillMaxWidth().height(52.dp).clip(CircleShape).background(White.copy(alpha = 0.10f)).border(1.dp, White.copy(alpha = 0.14f), CircleShape).padding(start = 16.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Rounded.Search, null, tint = Muted)
            Spacer(Modifier.width(10.dp))
            Box(Modifier.weight(1f)) {
                if (model.query.isEmpty()) Text("Songs, artists, albums, playlists", color = Muted, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                field()
            }
            if (model.query.isNotEmpty()) RoundButton(Icons.Rounded.Close, "Clear", { model.search("") }, tint = Muted, size = 20.dp)
        }
    }
    when (val results = model.results) {
        null -> Message(Icons.Rounded.Search, "Find something to play")
        else -> Loaded(results, { model.search(model.query) }) { r ->
            if (r.empty) Message(Icons.Rounded.SearchOff, "Nothing found for “${model.query.trim()}”")
            else LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 8.dp, bottom = pagePadding().calculateBottomPadding())) {
                r.top?.card?.let { c ->
                    item {
                        Row(
                            Modifier.padding(16.dp, 8.dp).fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(White.copy(alpha = 0.09f)).clickable { model.openCard(c) }.padding(14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Cover(c.art.pick(200), Modifier.size(84.dp), if (c.round) CircleShape else RoundedCornerShape(12.dp))
                            Column(Modifier.padding(start = 16.dp)) {
                                Text(c.title, style = MaterialTheme.typography.headlineSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                Text(c.subtitle, color = Muted, style = MaterialTheme.typography.bodyMedium, maxLines = 1)
                            }
                        }
                    }
                }
                val songs = (listOfNotNull(r.top?.track) + r.tracks).distinctBy { it.uri }
                if (songs.isNotEmpty()) item { Heading("Songs") }
                items(songs.take(12)) { t -> TrackRow(model, t, now, menu) { model.play(track = t) } }
                for ((title, cards) in listOf("Artists" to r.artists, "Albums" to r.albums, "Playlists" to r.playlists)) {
                    if (cards.isNotEmpty()) item { Shelf(title, cards, model) }
                }
            }
        }
    }
}

@Composable
private fun TrackRow(model: MystifyModel, t: Track, now: Now?, menu: (MenuSong) -> Unit, number: Int? = null, onClick: () -> Unit) = SongRow(
    t.title, t.artistNames, t.art.pick(64), onClick, number = number, current = now?.song?.uri == t.uri, playing = now?.playing == true,
    enabled = t.playable, explicit = t.explicit,
    onMenu = { menu(MenuSong(t.uri, t.title, t.artistNames, t.art.pick(300), t.album?.uri.orEmpty(), t.artists.firstOrNull()?.uri.orEmpty())) },
)

private val kinds = listOf("" to "All", "Playlist" to "Playlists", "Album" to "Albums", "Artist" to "Artists")

@Composable
private fun LibraryPage(model: MystifyModel, folder: String, title: String, now: Now?) = Refreshable(model) {
    var kind by remember { mutableStateOf("") }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = pagePadding()) {
        item { Text(title, Modifier.padding(16.dp, 8.dp).semantics { heading() }, style = MaterialTheme.typography.headlineMedium) }
        if (folder.isEmpty()) {
            item { Pills(kinds, kind) { kind = it } }
            // Always here, so the files on the phone can be reached without a connection.
            if (kind.isEmpty()) item { LibraryRow("Music on this phone", "Your own files", null, false, false, now, Icons.Rounded.PhoneAndroid) { model.open(Route.Page(LOCAL)) } }
        }
        when (val load = model.library(folder)) {
            is Load.Ready -> {
                val shown = load.value.items.filter { it.kind !in listOf("YourEpisodes", "Show", "Audiobook", "Episode", "Other") }
                    .filter { kind.isEmpty() || it.kind == kind || (kind == "Playlist" && it.kind in listOf("LikedSongs", "Folder")) }
                if (shown.isEmpty()) item { Text("Nothing here yet", Modifier.padding(16.dp, 24.dp), Muted) }
                items(shown, key = { it.uri }) { i ->
                    val current = now?.contextUri == i.uri || (i.kind == "LikedSongs" && now?.contextUri?.endsWith(":collection") == true)
                    LibraryRow(
                        i.name, if (i.kind == "LikedSongs" && i.count != null) "${count(i.count)} songs" else i.subtitle, i.art.pick(120), i.kind == "Artist", current, now,
                        if (i.kind == "Folder") Icons.Rounded.Folder else Icons.Rounded.MusicNote, i.pinned,
                    ) { if (i.kind == "Folder") model.open(Route.Folder(i.uri, i.name)) else if (i.kind == "LikedSongs") model.open(Route.Page(LIKED)) else model.openUri(i.uri, i.name) }
                }
            }
            is Load.Loading -> item { Box(Modifier.fillMaxWidth().padding(40.dp), Alignment.Center) { CircularProgressIndicator(Modifier.size(34.dp), Accent, 3.dp) } }
            is Load.Failed -> item {
                Column(Modifier.fillMaxWidth().padding(40.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(words(load.label), color = Muted, textAlign = TextAlign.Center)
                    Spacer(Modifier.height(16.dp))
                    Button(model::retry) { Text("Try again") }
                }
            }
        }
    }
}

@Composable
private fun LibraryRow(title: String, subtitle: String, image: String?, round: Boolean, current: Boolean, now: Now?, icon: ImageVector, pinned: Boolean = false, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(onClick = onClick, role = Role.Button).padding(16.dp, 7.dp), verticalAlignment = Alignment.CenterVertically,
) {
    Cover(image, Modifier.size(56.dp), if (round) CircleShape else RoundedCornerShape(9.dp), if (round) Icons.Rounded.Person else icon)
    Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
        Text(title, color = if (current) Accent else White, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (pinned) Icon(Icons.Rounded.PushPin, "Pinned", Modifier.size(14.dp).padding(end = 2.dp), Accent)
            Text(subtitle, color = Muted, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
    if (current) Bars(now?.playing == true)
}

/** The large cover, name and buttons at the top of a page. */
@Composable
private fun PageHead(image: String?, kind: String, title: String, icon: ImageVector = Icons.Rounded.MusicNote, detail: @Composable () -> Unit, actions: @Composable RowScope.() -> Unit) = Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
    Cover(image, Modifier.padding(top = 44.dp, bottom = 20.dp).align(Alignment.CenterHorizontally).shadow(30.dp, RoundedCornerShape(18.dp)).size(232.dp), RoundedCornerShape(18.dp), icon)
    if (kind.isNotEmpty()) Text(kind, color = Muted, style = MaterialTheme.typography.labelLarge)
    Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.displaySmall, maxLines = 3, overflow = TextOverflow.Ellipsis)
    detail()
    Row(Modifier.padding(vertical = 10.dp), verticalAlignment = Alignment.CenterVertically, content = actions)
}

@Composable
private fun CollectionView(model: MystifyModel, uri: String, now: Now?, menu: (MenuSong) -> Unit) = Refreshable(model) {
    Loaded(model.collection(uri), model::retry) { c ->
        val here = now?.contextUri == c.uri || (c.uri == LIKED && now?.contextUri?.endsWith(":collection") == true)
        LazyColumn(Modifier.fillMaxSize(), contentPadding = pagePadding()) {
            item {
                PageHead(c.image, c.kind, c.title, detail = {
                    if (c.by.isNotEmpty()) Text(
                        c.by, Modifier.then(if (c.byUri != null) Modifier.clickable { model.openUri(c.byUri) } else Modifier).padding(vertical = 3.dp), style = MaterialTheme.typography.titleSmall,
                    )
                    Text(c.detail, color = Muted, style = MaterialTheme.typography.bodySmall)
                }) {
                    PlayButton(here && now?.playing == true, false, 56.dp) { if (here) model.control { toggle() } else model.play(c.uri, shuffle = false) }
                    Spacer(Modifier.width(8.dp))
                    RoundButton(Icons.Rounded.Shuffle, "Shuffle play", { model.play(c.uri, shuffle = true) }, tint = if (here && now?.shuffle == true) Accent else White)
                    if (c.uri != LIKED) Like(model, c.uri)
                }
            }
            if (c.tracks.isEmpty()) item { Text("No songs here yet", Modifier.padding(16.dp), Muted) }
            itemsIndexed(c.tracks) { i, t ->
                TrackRow(model, t, now, menu, number = if (c.kind == "Album") i + 1 else null) { model.play(c.uri, t, c.uids.getOrNull(i).orEmpty()) }
            }
        }
    }
}

@Composable
fun Like(model: MystifyModel, uri: String) {
    val on = model.isSaved(uri)
    val scale by animateFloatAsState(if (on) 1.08f else 1f, spring(0.35f, 500f), label = "like")
    RoundButton(if (on) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder, if (on) "Remove from your library" else "Save to your library", { model.toggleSaved(uri) }, Modifier.graphicsLayer { scaleX = scale; scaleY = scale }, if (on) Pink else White)
}

@Composable
private fun ArtistView(model: MystifyModel, uri: String, now: Now?, menu: (MenuSong) -> Unit) = Refreshable(model) {
    Loaded(model.artist(uri), model::retry) { a ->
        val here = now?.contextUri == a.uri
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = pagePadding().calculateBottomPadding())) {
            item {
                Box(Modifier.fillMaxWidth().height(360.dp)) {
                    Cover(a.headerArt.pick(1000) ?: a.art.pick(640), Modifier.fillMaxSize().fadeOut(), RectangleShape, Icons.Rounded.Person)
                    Column(Modifier.align(Alignment.BottomStart).padding(16.dp, 0.dp)) {
                        Text(a.name, Modifier.semantics { heading() }, style = MaterialTheme.typography.displaySmall.copy(fontSize = 40.sp, lineHeight = 44.sp), maxLines = 2, overflow = TextOverflow.Ellipsis)
                        if (a.monthlyListeners > 0) Text("${count(a.monthlyListeners)} monthly listeners", color = Muted, style = MaterialTheme.typography.bodyMedium)
                    }
                }
                Row(Modifier.padding(16.dp, 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    PlayButton(here && now?.playing == true, false, 56.dp) { if (here) model.control { toggle() } else model.play(a.uri) }
                }
            }
            if (a.topTracks.isNotEmpty()) item { Heading("Popular") }
            items(a.topTracks.take(5)) { t -> TrackRow(model, t, now, menu) { model.play(a.uri, t) } }
            for ((title, cards) in listOf("Albums" to a.albums, "Singles and EPs" to a.singles)) if (cards.isNotEmpty()) item { Shelf(title, cards, model) }
        }
    }
}

private fun Modifier.fadeOut() = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
    drawContent()
    drawRect(Brush.verticalGradient(0.35f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
}

@Composable
private fun LocalPage(model: MystifyModel, now: Now?) {
    val context = LocalContext.current
    val permission = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_AUDIO else Manifest.permission.READ_EXTERNAL_STORAGE
    var allowed by remember { mutableStateOf(ContextCompat.checkSelfPermission(context, permission) == android.content.pm.PackageManager.PERMISSION_GRANTED) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed = it }
    LaunchedEffect(allowed) { if (allowed) model.loadLocalSongs() }
    val songs = model.localSongs
    when {
        !allowed -> Message(Icons.Rounded.LibraryMusic, "Mystify needs your permission to find the music on this phone. If nothing happens, allow it in Android’s settings.", "Allow") { ask.launch(permission) }
        songs == null -> Loaded(Load.Loading, {}) { }
        songs.isEmpty() -> Message(Icons.Rounded.LibraryMusic, "There are no music files on this phone.")
        else -> LazyColumn(Modifier.fillMaxSize(), contentPadding = pagePadding()) {
            item {
                PageHead(songs.first().image, "", "Music on this phone", Icons.Rounded.PhoneAndroid, detail = {
                    Text(if (songs.size == 1) "1 song" else "${count(songs.size.toLong())} songs", color = Muted, style = MaterialTheme.typography.bodySmall)
                }) {
                    PlayButton(now?.local == true && now.playing, false, 56.dp) { if (now?.local == true) model.control { toggle() } else model.playback.playLocal(songs, 0) }
                    Spacer(Modifier.width(8.dp))
                    RoundButton(Icons.Rounded.Shuffle, "Shuffle play", { model.playback.playLocal(songs, songs.indices.random(), true) })
                }
            }
            itemsIndexed(songs, key = { _, s -> s.uri }) { i, s ->
                SongRow(s.title, s.artist.ifEmpty { "Unknown artist" }, s.image, { model.playback.playLocal(songs, i) }, current = now?.song?.uri == s.uri, playing = now?.playing == true)
            }
        }
    }
}
