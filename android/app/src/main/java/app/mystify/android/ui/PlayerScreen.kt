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
import androidx.compose.ui.input.pointer.pointerInput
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
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private enum class View { COVER, LYRICS, QUEUE }

@Composable
fun PlayerScreen(
    model: MystifyModel, now: Now, starting: Boolean, glow: Color?, connect: ConnectState,
    close: () -> Unit, menu: () -> Unit, devices: () -> Unit, open: (String) -> Unit,
) {
    var view by remember { mutableStateOf(View.COVER) }
    val pull = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val far = with(LocalDensity.current) { 140.dp.toPx() }
    val drag = Modifier.draggable(
        rememberDraggableState { d -> scope.launch { pull.snapTo((pull.value + d).coerceAtLeast(0f)) } }, Orientation.Vertical,
        onDragStopped = { speed -> if (pull.value > far || speed > 2_500) close() else pull.animateTo(0f, spring(0.85f, 500f)) },
    )
    // A tap that misses a button must not reach the page below.
    val solid = Modifier.pointerInput(Unit) { detectTapGestures { } }

    GlassStage(
        Modifier.graphicsLayer { translationY = pull.value }.then(solid),
        behind = {
            Box(Modifier.fillMaxSize().night(glow))
            // Below Android 12 there is no blur, and a sharp cover would be in the way of the text.
            if (android.os.Build.VERSION.SDK_INT >= 31) Cover(
                now.song.image, Modifier.fillMaxSize().graphicsLayer { scaleX = 1.3f; scaleY = 1.3f; alpha = 0.5f }.blur(70.dp), RectangleShape,
            )
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Bottom.copy(alpha = 0.25f), Bottom.copy(alpha = 0.72f)))))
        },
    ) {
        Column(Modifier.fillMaxSize().systemBarsPadding().padding(horizontal = 24.dp).widthIn(max = 560.dp).align(Alignment.Center)) {
            Row(drag.fillMaxWidth().padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                RoundButton(Icons.Rounded.KeyboardArrowDown, "Close the player", close, Modifier.offset((-12).dp), size = 30.dp)
                Text(
                    now.contextTitle.ifEmpty { if (now.local) "On this phone" else "Now playing" }, Modifier.weight(1f), Muted,
                    textAlign = TextAlign.Center, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                if (now.local) Spacer(Modifier.width(48.dp)) else RoundButton(Icons.Rounded.MoreVert, "More", menu, Modifier.offset(12.dp))
            }
            AnimatedContent(view, Modifier.weight(1f).fillMaxWidth(), transitionSpec = { fadeIn(tween(200)) togetherWith fadeOut(tween(120)) }, label = "view") {
                when (it) {
                    View.COVER -> Box(drag.fillMaxSize(), Alignment.Center) {
                        val size by animateFloatAsState(if (now.playing) 1f else 0.88f, spring(0.7f, 260f), label = "cover")
                        Cover(
                            now.song.image, Modifier.fillMaxWidth().aspectRatio(1f, matchHeightConstraintsFirst = false)
                                .graphicsLayer { scaleX = size; scaleY = size }.shadow(36.dp, RoundedCornerShape(26.dp)), RoundedCornerShape(26.dp),
                        )
                    }
                    View.LYRICS -> if (now.local) Message(Icons.Rounded.Lyrics, "There are no lyrics for files yet.") else LyricsView(model, now)
                    View.QUEUE -> QueueView(now) { song -> model.control { skipTo(song) } }
                }
            }
            Row(Modifier.padding(top = 18.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(
                        now.song.title, Modifier.basicMarquee().then(if (now.albumUri.isNotEmpty()) Modifier.clickable { open(now.albumUri) } else Modifier),
                        style = MaterialTheme.typography.headlineSmall, maxLines = 1,
                    )
                    Text(
                        now.song.artist, if (now.artistUri.isNotEmpty()) Modifier.clickable { open(now.artistUri) } else Modifier, Muted,
                        style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
                if (!now.local) Like(model, now.song.uri)
            }
            SeekBar(now) { ms -> model.control { seek(ms) } }
            Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                RoundButton(Icons.Rounded.Shuffle, if (now.shuffle) "Shuffle is on" else "Shuffle is off", { model.control { toggleShuffle() } }, tint = if (now.shuffle) Accent else White)
                RoundButton(Icons.Rounded.SkipPrevious, "Previous", { model.control { previous() } }, Modifier.size(56.dp), size = 38.dp)
                PlayButton(now.playing, starting || now.buffering, 74.dp) { model.control { toggle() } }
                RoundButton(Icons.Rounded.SkipNext, "Next", { model.control { next() } }, Modifier.size(56.dp), size = 38.dp, enabled = now.canSkipNext)
                RoundButton(
                    if (now.repeat == Repeat.TRACK) Icons.Rounded.RepeatOne else Icons.Rounded.Repeat,
                    when (now.repeat) { Repeat.OFF -> "Repeat is off"; Repeat.CONTEXT -> "Repeats everything"; Repeat.TRACK -> "Repeats this song" },
                    { model.control { cycleRepeat() } }, tint = if (now.repeat == Repeat.OFF) White else Accent,
                )
            }
            Row(Modifier.padding(top = 8.dp, bottom = 14.dp).fillMaxWidth().glass(CircleShape, White.copy(alpha = 0.06f)).height(54.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                RoundButton(Icons.Rounded.Lyrics, "Lyrics", { view = if (view == View.LYRICS) View.COVER else View.LYRICS }, tint = if (view == View.LYRICS) Accent else White)
                val device = connect.devices.find { it.active }
                Row(Modifier.weight(1f).fillMaxHeight().clip(CircleShape).clickable(onClickLabel = "Choose a device", onClick = devices), Arrangement.Center, Alignment.CenterVertically) {
                    val here = now.local || device == null || model.playback.isThisPhone(device)
                    Icon(if (here) Icons.Rounded.PhoneAndroid else deviceIcon(device!!.kind), null, Modifier.size(18.dp), Muted)
                    Text(if (here) "This phone" else device!!.name, Modifier.padding(start = 8.dp), Muted, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                RoundButton(Icons.AutoMirrored.Rounded.QueueMusic, "Queue", { view = if (view == View.QUEUE) View.COVER else View.QUEUE }, tint = if (view == View.QUEUE) Accent else White)
            }
        }
    }
}

@Composable
private fun SeekBar(now: Now, seek: (Long) -> Unit) {
    val position by position(now)
    var held by remember(now.song.uri) { mutableStateOf<Float?>(null) }
    val length = now.durationMs.coerceAtLeast(1)
    val at = held ?: (position / length.toFloat())
    val grip by animateDpAsState(if (held != null) 9.dp else 5.dp, label = "grip")
    // Keep the knob where it was let go until the player reports the new place.
    LaunchedEffect(now.positionMs, now.asOfMs) { held = null }
    fun Offset.part(width: Int) = (x / width).coerceIn(0f, 1f)
    Column(Modifier.padding(top = 10.dp)) {
        Canvas(
            Modifier.fillMaxWidth().height(32.dp)
                .semantics {
                    contentDescription = "Position"
                    stateDescription = "${time((at * length).toLong())} of ${time(length)}"
                    progressBarRangeInfo = ProgressBarRangeInfo(at, 0f..1f)
                    setProgress { seek((it * length).toLong()); true }
                }
                .then(if (now.canSeek) Modifier.pointerInput(now.song.uri, length) {
                    detectTapGestures { o -> o.part(size.width).let { held = it; seek((it * length).toLong()) } }
                }.pointerInput(now.song.uri, length) {
                    detectHorizontalDragGestures(
                        onDragStart = { held = it.part(size.width) }, onDragCancel = { held = null },
                        onDragEnd = { held?.let { seek((it * length).toLong()) } },
                    ) { change, _ -> held = change.position.part(size.width) }
                } else Modifier),
        ) {
            val y = size.height / 2
            val w = 5.dp.toPx()
            drawLine(White.copy(alpha = 0.2f), Offset(0f, y), Offset(size.width, y), w, StrokeCap.Round)
            drawLine(White, Offset(0f, y), Offset(size.width * at, y), w, StrokeCap.Round)
            drawCircle(White, grip.toPx(), Offset(size.width * at, y))
        }
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Text(time((at * length).toLong()), color = Muted, style = MaterialTheme.typography.labelMedium)
            Text(time(now.durationMs), color = Muted, style = MaterialTheme.typography.labelMedium)
        }
    }
}

/** How many characters of a line are sung at [ms]. Its syllables count in bytes of UTF-8. */
internal fun sungChars(line: LyricLine, ms: Long): Int {
    if (line.syllables.isEmpty()) return line.words.length
    val next = line.syllables.firstOrNull { it.startMs > ms } ?: return line.words.length
    return String(line.words.toByteArray(), 0, next.start.coerceIn(0, line.words.toByteArray().size)).length
}

/** The line that is being sung, or -1 before the first. */
internal fun currentLine(lines: List<LyricLine>, ms: Long) = lines.indexOfLast { it.startMs <= ms }

@Composable
private fun LyricsView(model: MystifyModel, now: Now) = when (val load = model.lyrics(now.song.uri)) {
    is Load.Loading -> Loaded(load, {}) { }
    is Load.Failed -> Message(Icons.Rounded.Lyrics, if (load.label == "offline") words("offline") else "There are no lyrics for this song.")
    is Load.Ready -> {
        val lyrics = load.value
        val position by position(now)
        val current by remember(lyrics) { derivedStateOf { if (lyrics.synced) currentLine(lyrics.lines, position) else -1 } }
        val list = rememberLazyListState()
        val dragged by list.interactionSource.let { source ->
            produceState(false, source) {
                source.interactions.collect {
                    if (it is androidx.compose.foundation.interaction.DragInteraction.Start) value = true
                    else if (it is androidx.compose.foundation.interaction.DragInteraction.Stop) { delay(3_000); value = false }
                }
            }
        }
        LaunchedEffect(current, dragged) { if (current >= 0 && !dragged) list.animateScrollToItem(current, -list.layoutInfo.viewportSize.height / 3) }
        LazyColumn(Modifier.fillMaxSize().fadedEdges(), list, PaddingValues(vertical = 40.dp)) {
            itemsIndexed(lyrics.lines) { i, line ->
                val sung = if (i == current) sungChars(line, position) else 0
                val base = if (!lyrics.synced) White else if (i < current) White.copy(alpha = 0.55f) else White.copy(alpha = 0.32f)
                Text(
                    buildAnnotatedString {
                        append(line.words.ifBlank { "♪" })
                        addStyle(SpanStyle(White), 0, sung.coerceAtMost(length))
                    },
                    Modifier.fillMaxWidth().then(if (lyrics.synced && now.canSeek) Modifier.clickable(null, null, onClickLabel = "Play from here") { model.control { seek(line.startMs) } } else Modifier)
                        .padding(vertical = 9.dp),
                    base, style = MaterialTheme.typography.headlineMedium,
                )
            }
            lyrics.providerDisplayName?.let { item { Text("Lyrics from $it", Modifier.padding(top = 24.dp), Faint, style = MaterialTheme.typography.bodySmall) } }
        }
    }
}

private fun Modifier.fadedEdges() = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
    drawContent()
    drawRect(Brush.verticalGradient(0f to Color.Transparent, 0.08f to Color.Black, 0.9f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
}

@Composable
private fun QueueView(now: Now, skipTo: (Song) -> Unit) {
    if (now.next.isEmpty()) return Message(Icons.AutoMirrored.Rounded.QueueMusic, "Nothing comes after this song.")
    val (queued, rest) = now.next.partition { it.queued }
    LazyColumn(Modifier.fillMaxSize().fadedEdges(), contentPadding = PaddingValues(vertical = 24.dp)) {
        for ((title, songs) in listOf("In your queue" to queued, "Next" to rest)) if (songs.isNotEmpty()) {
            item { Heading(title) }
            items(songs) { s -> SongRow(s.title.ifEmpty { "Loading…" }, s.artist, s.image, { skipTo(s) }) }
        }
    }
}

fun deviceIcon(kind: String): ImageVector = when (kind) {
    "phone" -> Icons.Rounded.PhoneAndroid
    "tablet" -> Icons.Rounded.TabletAndroid
    "computer" -> Icons.Rounded.Computer
    "tv" -> Icons.Rounded.Tv
    "car" -> Icons.Rounded.DirectionsCar
    "console" -> Icons.Rounded.SportsEsports
    "watch" -> Icons.Rounded.Watch
    else -> Icons.Rounded.Speaker
}
