// The fonts of the page. Skia in a browser sees none of the system's, and
// Compose brings one face, Roboto in its regular weight: none for Japanese
// or for emoji, and no bold one, in place of which it thickens the regular.
// They lie beside the page, and are fetched once the screens have drawn.
// Until they are there, and where they cannot be had, text is drawn with
// what Compose brings.
@file:OptIn(ExperimentalWasmJsInterop::class, UnsafeWasmMemoryApi::class, ExperimentalTextApi::class)

package de.autumnal.niketsu.web

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.platform.LocalFontFamilyResolver
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.font.createFontFamilyResolver
import androidx.compose.ui.text.platform.Font
import androidx.compose.ui.text.platform.SystemFont
import kotlin.js.ExperimentalWasmJsInterop
import kotlin.js.Promise
import kotlin.wasm.unsafe.UnsafeWasmMemoryApi
import kotlin.wasm.unsafe.withScopedMemoryAllocator
import kotlinx.coroutines.await

/** Where they lie, beside the page: written there as it is built. */
private val FONTS = listOf("fonts/ipaexg.ttf", "fonts/emoji.ttf")

/** The bold face of the font Compose brings, and the name that one has. */
private const val BOLD = "fonts/roboto-bold.ttf"
private const val BROUGHT = "Roboto"

/** What is at [address], or nothing where it cannot be had. */
private fun fetched(address: String): Promise<JsAny?> =
    js("fetch(address).then(answer => answer.ok ? answer.arrayBuffer() : null, () => null)")

private fun size(buffer: JsAny): Int = js("buffer.byteLength")

private fun copy(buffer: JsAny, size: Int, to: Int): Unit =
    js("new Int8Array(wasmExports.memory.buffer, to, size).set(new Int8Array(buffer))")

internal fun JsAny.bytes(): ByteArray {
    val size = size(this)
    return withScopedMemoryAllocator { allocator ->
        val at = allocator.allocate(size)
        copy(this, size, at.address.toInt())
        ByteArray(size) { (at + it).loadByte() }
    }
}

/**
 * [content] with the fonts of the page, once they are there: those for
 * Japanese and emoji to fall back on, and the bold face for what is bold, as a
 * phone has one. The screens are told of no font: they get the type they ask
 * Material for, in a family of the face Compose brings and the bold one.
 */
@Composable
internal fun WithFonts(content: @Composable () -> Unit) {
    var fonts by remember { mutableStateOf<FontFamily.Resolver?>(null) }
    var family by remember { mutableStateOf<FontFamily?>(null) }
    LaunchedEffect(Unit) {
        withFrameNanos {}
        // the smallest first: it changes what is on the screen already
        fetched(BOLD).await<JsAny?>()?.let {
            family = FontFamily(SystemFont(BROUGHT), Font(BOLD, it.bytes(), FontWeight.Bold))
        }
        val loaded = createFontFamilyResolver()
        var any = false
        for (name in FONTS) {
            val font = fetched(name).await<JsAny?>() ?: continue
            // each a family of its own, which is how a font is taken in to fall
            // back on; one that Skia cannot read is left out
            any = runCatching { loaded.preload(FontFamily(Font(name, font.bytes()))) }.isSuccess || any
        }
        if (any) fonts = loaded
    }
    CompositionLocalProvider(LocalFontFamilyResolver provides (fonts ?: LocalFontFamilyResolver.current)) {
        val usual = MaterialTheme.typography
        val type = family?.let { remember(it, usual) { usual.of(it) } } ?: usual
        MaterialTheme(typography = type, content = content)
    }
}

/** Material's type, each of its styles in [family]. */
private fun Typography.of(family: FontFamily): Typography {
    fun TextStyle.own() = copy(fontFamily = family)
    return copy(
        displayLarge = displayLarge.own(),
        displayMedium = displayMedium.own(),
        displaySmall = displaySmall.own(),
        headlineLarge = headlineLarge.own(),
        headlineMedium = headlineMedium.own(),
        headlineSmall = headlineSmall.own(),
        titleLarge = titleLarge.own(),
        titleMedium = titleMedium.own(),
        titleSmall = titleSmall.own(),
        bodyLarge = bodyLarge.own(),
        bodyMedium = bodyMedium.own(),
        bodySmall = bodySmall.own(),
        labelLarge = labelLarge.own(),
        labelMedium = labelMedium.own(),
        labelSmall = labelSmall.own(),
    )
}
