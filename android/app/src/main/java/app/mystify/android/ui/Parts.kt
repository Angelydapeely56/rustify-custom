package app.mystify.android.ui

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.selection.selectable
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
import app.mystify.android.R
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.core.graphics.drawable.toBitmap
import androidx.core.graphics.get
import coil3.SingletonImageLoader
import coil3.asDrawable
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.request.crossfade

/** A cover with a quiet stand-in while it loads or when there is none. */
@Composable
fun Cover(image: String?, modifier: Modifier = Modifier, shape: Shape = RoundedCornerShape(10.dp), icon: ImageVector = Icons.Rounded.MusicNote) {
    Box(modifier.clip(shape).background(Brush.linearGradient(listOf(Color(0xFF50496D), Color(0xFF211E32)))), Alignment.Center) {
        Icon(icon, null, Modifier.fillMaxSize(0.38f), White.copy(alpha = 0.45f))
        if (image != null) {
            val request = ImageRequest.Builder(LocalContext.current).data(image).crossfade(200).build()
            AsyncImage(request, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        }
    }
}

/** The strongest color of a picture, for the glow behind the page. */
@Composable
fun coverColor(image: String?): Color? {
    val context = LocalContext.current
    return produceState<Color?>(null, image) {
        if (image == null) return@produceState
        val request = ImageRequest.Builder(context).data(image).size(24).allowHardware(false).build()
        val result = SingletonImageLoader.get(context).execute(request) as? SuccessResult ?: return@produceState
        value = strongest(result.image.asDrawable(context.resources).toBitmap(24, 24))
    }.value
}

/** Averages the pixels by how colorful they are, so a small bright shape beats a grey background. */
internal fun strongest(b: android.graphics.Bitmap): Color {
    var (r, g, bl) = Triple(0f, 0f, 0f)
    var sum = 0f
    val hsv = FloatArray(3)
    for (x in 0 until b.width) for (y in 0 until b.height) {
        val p = b[x, y]
        android.graphics.Color.colorToHSV(p, hsv)
        val weight = hsv[1] * hsv[1] * hsv[2] + 0.01f
        r += (p shr 16 and 255) * weight; g += (p shr 8 and 255) * weight; bl += (p and 255) * weight
        sum += weight
    }
    val rgb = ((r / sum).toLong() shl 16) or ((g / sum).toLong() shl 8) or (bl / sum).toLong()
    return glowOf(rgb)!!
}

@Composable
fun RoundButton(icon: ImageVector, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, tint: Color = White, size: Dp = 24.dp, enabled: Boolean = true) =
    IconButton(onClick, modifier.size(48.dp), enabled) { Icon(icon, label, Modifier.size(size), if (enabled) tint else Faint.copy(alpha = 0.5f)) }

@Composable
fun PlayButton(playing: Boolean, busy: Boolean, size: Dp, onClick: () -> Unit) {
    val press = remember { MutableInteractionSource() }
    val down by press.collectIsPressedAsState()
    val scale by animateFloatAsState(if (down) 0.92f else 1f, spring(0.5f, 700f), label = "press")
    Box(
        Modifier.size(size).graphicsLayer { scaleX = scale; scaleY = scale }.clip(CircleShape)
            .background(Brush.linearGradient(listOf(Color.White, Color(0xFFDACFFF))))
            .clickable(press, ripple(color = Ink), role = Role.Button, onClick = onClick)
            .semantics { contentDescription = if (busy) "Starting" else if (playing) "Pause" else "Play" },
        Alignment.Center,
    ) {
        if (busy) CircularProgressIndicator(Modifier.size(size * 0.42f), Ink, 2.5.dp)
        else Icon(if (playing) Icons.Rounded.Pause else Icons.Rounded.PlayArrow, null, Modifier.size(size * 0.56f), Ink)
    }
}

@Composable
fun Pill(text: String, on: Boolean, onClick: () -> Unit) = Text(
    text,
    Modifier.clip(CircleShape).background(if (on) White else White.copy(alpha = 0.10f))
        .selectable(on, role = Role.Tab, onClick = onClick).heightIn(min = 36.dp).wrapContentHeight().padding(horizontal = 16.dp),
    if (on) Ink else White, style = MaterialTheme.typography.labelLarge, maxLines = 1,
)

@Composable
fun Pills(items: List<Pair<String, String>>, on: String, choose: (String) -> Unit) = Row(
    Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 6.dp), Arrangement.spacedBy(8.dp),
) { items.forEach { (id, label) -> Pill(label, id == on) { choose(id) } } }

/** Bars that move while a song plays. They stand still for people who turned animations off. */
@Composable
fun Bars(playing: Boolean, modifier: Modifier = Modifier, color: Color = Accent) {
    val beat = remember { Animatable(0f) }
    LaunchedEffect(playing) { if (playing) beat.animateTo(beat.value + 1f, infiniteRepeatable(tween(1100, easing = LinearEasing))) }
    Canvas(modifier.size(18.dp).semantics { contentDescription = "Now playing" }) {
        repeat(4) { i ->
            val level = if (playing) 0.35f + 0.65f * (0.5f + 0.5f * kotlin.math.sin((beat.value * 2 + i * 0.37f) * Math.PI.toFloat() * 2)) else 0.35f
            val h = size.height * level
            val w = size.width / 6
            drawRoundRect(color, Offset(i * w * 1.6f, (size.height - h) / 2), androidx.compose.ui.geometry.Size(w, h), androidx.compose.ui.geometry.CornerRadius(w / 2))
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun SongRow(
    title: String, artist: String, image: String?, onClick: () -> Unit, modifier: Modifier = Modifier, number: Int? = null,
    current: Boolean = false, playing: Boolean = false, enabled: Boolean = true, explicit: Boolean = false, onMenu: (() -> Unit)? = null,
) = Row(
    modifier.fillMaxWidth().combinedClickable(onLongClickLabel = "More", onLongClick = onMenu, onClick = onClick)
        .heightIn(min = 60.dp).padding(start = 16.dp, end = 4.dp).alpha(if (enabled) 1f else 0.4f),
    verticalAlignment = Alignment.CenterVertically,
) {
    if (number != null) Box(Modifier.width(30.dp)) {
        if (current) Bars(playing) else Text("$number", color = Faint, style = MaterialTheme.typography.bodyMedium)
    } else {
        Cover(image, Modifier.size(46.dp), RoundedCornerShape(7.dp))
        Spacer(Modifier.width(12.dp))
    }
    Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
        Text(title, color = if (current) Accent else White, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (explicit) {
                Text("E", Modifier.clip(RoundedCornerShape(3.dp)).background(White.copy(alpha = 0.22f)).padding(horizontal = 4.dp).semantics { contentDescription = "Explicit" }, style = MaterialTheme.typography.labelSmall)
                Spacer(Modifier.width(6.dp))
            }
            Text(artist, color = Muted, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
    if (current && number == null) Bars(playing, Modifier.padding(horizontal = 8.dp))
    if (onMenu != null) RoundButton(Icons.Rounded.MoreVert, "More for $title", onMenu, tint = Muted, size = 20.dp) else Spacer(Modifier.width(12.dp))
}

@Composable
fun CardTile(title: String, subtitle: String, image: String?, round: Boolean, onClick: () -> Unit, width: Dp = 148.dp) = Column(
    Modifier.width(width).clip(RoundedCornerShape(16.dp)).clickable(onClick = onClick, role = Role.Button).padding(6.dp),
) {
    Cover(image, Modifier.fillMaxWidth().aspectRatio(1f), if (round) CircleShape else RoundedCornerShape(12.dp), if (round) Icons.Rounded.Person else Icons.Rounded.MusicNote)
    Spacer(Modifier.height(8.dp))
    Text(title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
    if (subtitle.isNotEmpty()) Text(subtitle, color = Muted, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
}

@Composable
fun Heading(text: String, modifier: Modifier = Modifier) = Text(
    text, modifier.padding(start = 16.dp, end = 16.dp, top = 24.dp, bottom = 8.dp).semantics { heading() }, style = MaterialTheme.typography.titleLarge,
)

/** Shows [content] once it is loaded, and says so when it could not be. */
@Composable
fun <T> Loaded(load: Load<T>, retry: () -> Unit, content: @Composable (T) -> Unit) = when (load) {
    is Load.Ready -> content(load.value)
    is Load.Loading -> Box(Modifier.fillMaxSize(), Alignment.Center) { CircularProgressIndicator(Modifier.size(34.dp), Accent, 3.dp) }
    is Load.Failed -> Message(Icons.Rounded.CloudOff, words(load.label), "Try again", retry)
}

@Composable
fun Message(icon: ImageVector, text: String, action: String? = null, onAction: () -> Unit = {}) = Column(
    Modifier.fillMaxSize().padding(horizontal = 40.dp).padding(bottom = 120.dp), Arrangement.Center, Alignment.CenterHorizontally,
) {
    Icon(icon, null, Modifier.size(40.dp), Faint)
    Spacer(Modifier.height(14.dp))
    Text(text, color = Muted, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
    if (action != null) {
        Spacer(Modifier.height(18.dp))
        Button(onAction) { Text(action) }
    }
}

@Composable
fun Logo(size: Dp) = Image(painterResource(R.drawable.logo), null, Modifier.size(size))
