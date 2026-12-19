// The fonts of the page. Skia in a browser sees none of the system's, and
// Compose brings none for Japanese or for emoji: they lie beside the page,
// and are fetched once the screens have drawn. Until they are there, and
// where they cannot be had, text is drawn with the fonts Compose brings.
@file:OptIn(ExperimentalWasmJsInterop::class, UnsafeWasmMemoryApi::class)

package de.autumnal.niketsu.web

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.platform.LocalFontFamilyResolver
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.createFontFamilyResolver
import androidx.compose.ui.text.platform.Font
import kotlin.js.ExperimentalWasmJsInterop
import kotlin.js.Promise
import kotlin.wasm.unsafe.UnsafeWasmMemoryApi
import kotlin.wasm.unsafe.withScopedMemoryAllocator
import kotlinx.coroutines.await

/** Where they lie, beside the page: written there as it is built. */
private val FONTS = listOf("fonts/japanese.ttc", "fonts/emoji.ttf")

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

/** [content] with the fonts of the page to fall back on, once they are there. */
@Composable
internal fun WithFonts(content: @Composable () -> Unit) {
    var fonts by remember { mutableStateOf<FontFamily.Resolver?>(null) }
    LaunchedEffect(Unit) {
        withFrameNanos {}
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
    CompositionLocalProvider(LocalFontFamilyResolver provides (fonts ?: LocalFontFamilyResolver.current), content = content)
}
