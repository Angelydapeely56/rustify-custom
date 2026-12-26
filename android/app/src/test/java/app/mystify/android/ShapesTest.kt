package app.mystify.android

import app.mystify.android.core.*
import app.mystify.android.ui.currentLine
import app.mystify.android.ui.sungChars
import kotlinx.serialization.KSerializer
import kotlinx.serialization.json.*
import kotlinx.serialization.serializer
import org.junit.Assert.*
import org.junit.Test

class ShapesTest {
    private val shapes = json.parseToJsonElement(javaClass.getResource("/shapes.json")!!.readText()).jsonObject
    private val writer = Json(json) { encodeDefaults = true; explicitNulls = false }

    /** Everything Kotlin reads has to be in what Rust writes, with the same value. */
    private inline fun <reified T> check(name: String): T {
        val rust = shapes.getValue(name)
        val value = json.decodeFromJsonElement<T>(rust)
        assertPart(name, writer.encodeToJsonElement(serializer<T>() as KSerializer<T>, value), rust)
        return value
    }

    private fun assertPart(at: String, kotlin: JsonElement, rust: JsonElement?) {
        when (kotlin) {
            is JsonObject -> kotlin.forEach { (k, v) -> assertPart("$at.$k", v, (rust as? JsonObject)?.let { it[k] ?: it[k.replaceFirstChar(Char::uppercase)] }) }
            is JsonArray -> {
                assertEquals(at, kotlin.size, (rust as? JsonArray)?.size)
                kotlin.forEachIndexed { i, v -> assertPart("$at[$i]", v, (rust as JsonArray)[i]) }
            }
            is JsonPrimitive -> {
                assertNotNull("$at is not in the JSON from Rust", rust)
                val (a, b) = kotlin to rust!!.jsonPrimitive
                if (a.doubleOrNull != null) assertEquals(at, a.double, b.double, 1e-6) else assertEquals(at, a, b)
            }
        }
    }

    @Test
    fun readsEverythingRustWrites() {
        assertEquals("Tides", check<Home>("home").sections[0].cards[0].title)
        assertEquals("Tides", check<SearchResults>("search_card").top?.card?.title)
        assertEquals("Low Sun", check<SearchResults>("search_track").top?.track?.title)
        assertTrue(check<Library>("library").items[0].pinned)
        assertEquals(listOf("u"), check<PlaylistPage>("playlist").uids)
        assertEquals("2024", check<AlbumPage>("album").year)
        assertEquals(5L, check<ArtistPage>("artist").monthlyListeners)
        assertEquals("Ana", check<Profile>("profile").displayName)
        val state = check<ConnectState>("state")
        assertEquals("Low Sun", state.player!!.song.title)
        assertTrue(state.player!!.next[0].queued)
    }

    @Test
    fun lyricsCountBytesNotLetters() {
        val lyrics = check<Lyrics>("lyrics")
        assertTrue(lyrics.synced)
        // "Ü" takes two bytes, so byte 3 is the third letter.
        assertEquals(2, sungChars(lyrics.lines[0], 1))
        assertEquals(4, sungChars(lyrics.lines[0], 2))
        assertEquals(-1, currentLine(lyrics.lines, 0))
        assertEquals(0, currentLine(lyrics.lines, 500))
    }
}
