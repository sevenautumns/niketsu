package de.autumnal.niketsu.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

// Every colour and every size of the screens. No other file names one.

/** Sizes that are not left to the content or to Material. */
internal object Size {
    val None = 0.dp
    val XS = 2.dp
    val S = 4.dp
    val M = 8.dp
    val L = 16.dp
    val XL = 32.dp

    /** A button that shows a glyph, and the bar it stands in. */
    val Touch = 44.dp

    /** A row of a list: the rows lie together, so a finger has room. */
    val Row = 40.dp

    val Glyph = 20.dp
    val Mark = 12.dp
    val Line = 1.dp

    /** The line that says where in the video it is, and its handle. */
    val Track = 4.dp
    val Thumb = 14.dp

    val Round = 8.dp

    /** A form is no wider, on a tablet, and so is what stands over a video. */
    val Form = 400.dp

    /** A screen that is lower holds a video and nothing beside it. */
    val Low = 480.dp

    /** A screen that is wider has the chat beside the video. */
    val Wide = 840.dp

    /** The shorter side of a phone is less: it is turned to fill the screen. */
    val Phone = 600.dp

    /** What is kept for the chat, and what for the picture, while there is little room. */
    val LeastChat = 120.dp
    val LeastPicture = 96.dp

    /** Material's switch is made for rows that are higher. */
    const val SWITCH = 0.7f

    /** The shape of the picture's place, whatever shape the video has. */
    const val PICTURE = 16f / 9f

    /** How much of a wide screen is the video's. */
    const val VIDEO_SIDE = 0.68f
    const val VIDEO_HEIGHT = 0.6f
}

/** What a theme is made of: the palette of the desktop window's themes. */
@Immutable
internal class Palette(
    val ground: Color,
    val text: Color,
    val accent: Color,
    val good: Color,
    val warning: Color,
    val error: Color,
)

private val Light = Palette(
    ground = Color(0xFFFFFFFF),
    text = Color(0xFF000000),
    accent = Color(0xFF5865F2),
    good = Color(0xFF12664F),
    warning = Color(0xFFB77E33),
    error = Color(0xFFC3423F),
)

private val Dark = Palette(
    ground = Color(0xFF2B2D31),
    text = Color(0xFFE6E6E6),
    accent = Color(0xFF5865F2),
    good = Color(0xFF12664F),
    warning = Color(0xFFFFC14E),
    error = Color(0xFFC3423F),
)

/** A palette as the screens draw with it: each colour reads on every ground. */
@Immutable
private class Colours(palette: Palette) {
    private val ground = palette.ground
    private val raised = lerp(ground, palette.text, 0.07f)
    private val picked = lerp(ground, palette.accent, 0.28f)

    /** The ground that is nearest to the text: what reads there reads on all. */
    private val hardest = listOf(ground, raised, picked).minBy { contrast(it, palette.text) }
    private val text = palette.text.readOn(hardest)
    private val muted = lerp(palette.text, ground, 0.3f).readOn(hardest)
    private val accent = palette.accent.readOn(hardest)
    val good = palette.good.readOn(hardest)
    val warning = palette.warning.readOn(hardest)
    private val error = palette.error.readOn(hardest)

    val material: ColorScheme = run {
        val onAccent = listOf(Color.Black, Color.White).maxBy { contrast(it, accent) }
        val base = if (ground.luminance() < 0.18f) darkColorScheme() else lightColorScheme()
        base.copy(
            primary = accent,
            onPrimary = onAccent,
            secondaryContainer = picked,
            onSecondaryContainer = text,
            background = ground,
            onBackground = text,
            surface = ground,
            onSurface = text,
            surfaceVariant = raised,
            onSurfaceVariant = muted,
            surfaceContainer = raised,
            surfaceContainerHigh = raised,
            surfaceContainerHighest = lerp(ground, palette.text, 0.13f),
            outline = lerp(ground, text, 0.5f),
            outlineVariant = lerp(ground, text, 0.16f),
            error = error,
        )
    }
}

private fun contrast(a: Color, b: Color): Float {
    val (light, dark) = listOf(a.luminance(), b.luminance()).sortedDescending()
    return (light + 0.05f) / (dark + 0.05f)
}

/** What a text needs to be read: 4.5 to 1, by the WCAG. */
private const val READS = 4.6f

/** This colour, moved away from [ground] as little as it takes to be read there. */
private fun Color.readOn(ground: Color): Color {
    val away = if (ground.luminance() < 0.18f) Color.White else Color.Black
    val steps = generateSequence(0f) { it + 0.01f }.takeWhile { it < 1f }
    return steps.map { lerp(this, away, it) }.firstOrNull { contrast(it, ground) >= READS } ?: away
}

private val LightColours by lazy { Colours(Light) }
private val DarkColours by lazy { Colours(Dark) }
private val LocalColours = staticCompositionLocalOf<Colours> { error("no NiketsuTheme around it") }

/** The theme is the system's, dark or light. */
@Composable
fun NiketsuTheme(content: @Composable () -> Unit) {
    val colours = if (isSystemInDarkTheme()) DarkColours else LightColours
    CompositionLocalProvider(LocalColours provides colours) {
        MaterialTheme(colours.material, content = content)
    }
}

/** The one mapping of a tone to a colour. Good and Warning are none of Material's. */
@Composable
@ReadOnlyComposable
internal fun Tone.colour(): Color = when (this) {
    Tone.Normal -> MaterialTheme.colorScheme.onSurface
    Tone.Muted -> MaterialTheme.colorScheme.onSurfaceVariant
    Tone.Accent -> MaterialTheme.colorScheme.primary
    Tone.Good -> LocalColours.current.good
    Tone.Warning -> LocalColours.current.warning
    Tone.Error -> MaterialTheme.colorScheme.error
}

/** The colour of what cannot be pressed now. */
internal fun Color.faded() = copy(alpha = 0.38f)

/** What lies around a picture, and on it, which is dark in every theme. */
internal val PictureGround = Color.Black
internal val OnPicture = Color.White
internal val PictureShade = Color.Black.copy(alpha = 0.5f)
internal val PictureNote = Color.Black.copy(alpha = 0.65f)

/** What stands on a picture has the colours of the dark theme. */
@Composable
internal fun PictureTheme(content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalColours provides DarkColours) {
        MaterialTheme(DarkColours.material, content = content)
    }

@Composable
internal fun Toned(
    said: Said,
    modifier: Modifier = Modifier,
    style: TextStyle = MaterialTheme.typography.bodyMedium,
    lines: Int = 1,
) = Text(
    said.text,
    modifier,
    color = said.tone.colour(),
    style = style,
    maxLines = lines,
    overflow = TextOverflow.Ellipsis,
)
