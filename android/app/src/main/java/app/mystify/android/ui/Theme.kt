package app.mystify.android.ui

import android.os.Build
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.mystify.android.R
import com.kyant.backdrop.Backdrop
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import com.kyant.backdrop.drawBackdrop
import com.kyant.backdrop.effects.blur
import com.kyant.backdrop.effects.lens
import com.kyant.backdrop.effects.vibrancy

// The colors of the desktop app, see `crates/mystify/src/ui_kit.rs`.
val White = Color(0xFFFAF9FF)
val Muted = Color(0xFFB9B7CB)
val Faint = Color(0xFF9896AF)
val Accent = Color(0xFFC0ADFF)
val Ink = Color(0xFF1B1033)
val Pink = Color(0xFFFF83AC)
val Top = Color(0xFF211C38)
val Bottom = Color(0xFF090911)
val Sheet = Color(0xFF1D1930)

@OptIn(ExperimentalTextApi::class)
private val Inter = FontFamily(
    listOf(FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold, FontWeight.ExtraBold).map {
        Font(R.font.inter, it, variationSettings = FontVariation.Settings(FontVariation.weight(it.weight)))
    },
)

private fun style(size: Int, line: Int, weight: FontWeight = FontWeight.Normal, spacing: Double = 0.0) =
    TextStyle(fontFamily = Inter, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, letterSpacing = spacing.sp)

private val Type = Typography(
    displaySmall = style(32, 38, FontWeight.ExtraBold, -0.8),
    headlineMedium = style(26, 32, FontWeight.Bold, -0.5),
    headlineSmall = style(22, 28, FontWeight.Bold, -0.3),
    titleLarge = style(19, 25, FontWeight.Bold, -0.2),
    titleMedium = style(15, 20, FontWeight.SemiBold),
    titleSmall = style(14, 18, FontWeight.SemiBold),
    bodyLarge = style(16, 23),
    bodyMedium = style(14, 20),
    bodySmall = style(13, 17),
    labelLarge = style(14, 18, FontWeight.SemiBold),
    labelMedium = style(12, 16, FontWeight.Medium),
    labelSmall = style(11, 14, FontWeight.Medium),
)

@Composable
fun MystifyTheme(content: @Composable () -> Unit) = MaterialTheme(
    colorScheme = darkColorScheme(
        primary = Accent, onPrimary = Ink, secondary = Accent, onSecondary = Ink, background = Bottom, onBackground = White,
        surface = Sheet, onSurface = White, surfaceVariant = Sheet, onSurfaceVariant = Muted, surfaceContainerLow = Sheet,
        surfaceContainer = Sheet, surfaceContainerHigh = Color(0xFF272240), outline = Faint, error = Pink,
    ),
    typography = Type,
    content = content,
)

/** The picture that glass bends: whatever lies below it. */
private val LocalBackdrop = staticCompositionLocalOf<Backdrop?> { null }

/** Draws [behind] and puts [glass] on top, whose [glass] surfaces blur what is behind them. */
@Composable
fun GlassStage(modifier: Modifier = Modifier, behind: @Composable BoxScope.() -> Unit, glass: @Composable BoxScope.() -> Unit) {
    val backdrop = rememberLayerBackdrop()
    Box(modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().layerBackdrop(backdrop), content = behind)
        CompositionLocalProvider(LocalBackdrop provides backdrop) { glass() }
    }
}

/** Liquid Glass where Android can draw it (12 and up, bent edges from 13), or else a plain panel. */
@Composable
fun Modifier.glass(shape: Shape, tint: Color = Ink.copy(alpha = 0.42f), depth: Dp = 20.dp): Modifier {
    val backdrop = LocalBackdrop.current
    if (backdrop == null || Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
        return clip(shape).background(Color(0xF2221D38)).border(1.dp, White.copy(alpha = 0.12f), shape)
    }
    return drawBackdrop(
        backdrop = backdrop,
        shape = { shape },
        effects = {
            vibrancy()
            blur(10.dp.toPx())
            lens(depth.toPx() * 0.6f, depth.toPx())
        },
        onDrawSurface = { drawRect(tint) },
    )
}

/** The night sky of Mystify with a glow in the color of what is playing. */
@Composable
fun Modifier.night(color: Color?): Modifier {
    val glow by animateColorAsState(color ?: Color(0xFF6D55B8), tween(900), label = "glow")
    return drawBehind {
        drawRect(Brush.linearGradient(listOf(Top, Bottom), Offset.Zero, Offset(size.width * 0.35f, size.height)))
        drawRect(Brush.radialGradient(listOf(glow.copy(alpha = 0.42f), glow.copy(alpha = 0f)), Offset(size.width * 0.7f, size.height * 0.04f), size.height * 0.62f))
    }
}

/** A glow needs some strength, whatever the cover looks like. */
fun glowOf(rgb: Long?): Color? {
    if (rgb == null) return null
    val hsv = FloatArray(3)
    android.graphics.Color.colorToHSV((0xFF000000 or rgb).toInt(), hsv)
    return Color.hsv(hsv[0], hsv[1].coerceAtLeast(0.52f), 0.84f)
}
