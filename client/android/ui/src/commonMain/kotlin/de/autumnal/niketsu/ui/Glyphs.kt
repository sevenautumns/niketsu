package de.autumnal.niketsu.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

// The few glyphs there are. An icon takes the colour around it.

internal object Glyphs {
    val Play = glyph("play") {
        moveTo(8f, 5f)
        lineTo(19f, 12f)
        lineTo(8f, 19f)
        close()
    }

    val Pause = glyph("pause") {
        bar(6f)
        bar(14f)
    }

    val Send = glyph("send") {
        moveTo(3f, 20f)
        lineTo(21f, 12f)
        lineTo(3f, 4f)
        lineTo(3f, 10f)
        lineTo(15f, 12f)
        lineTo(3f, 14f)
        close()
    }

    private fun PathBuilder.bar(left: Float) {
        moveTo(left, 5f)
        horizontalLineToRelative(4f)
        verticalLineToRelative(14f)
        horizontalLineToRelative(-4f)
        close()
    }

    private fun glyph(name: String, outline: PathBuilder.() -> Unit): ImageVector {
        val side = 24
        return ImageVector.Builder(name, side.dp, side.dp, side.toFloat(), side.toFloat())
            .path(fill = SolidColor(Color.Black), pathBuilder = outline)
            .build()
    }
}
