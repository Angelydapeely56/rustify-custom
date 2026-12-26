package app.mystify.android

import app.mystify.android.core.*
import app.mystify.android.play.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.serialization.json.*

/** Spotify as the tests want it. [answers] hold the pages, [on] reacts to commands. */
class FakeCore(val state: MutableStateFlow<ConnectState> = MutableStateFlow(ConnectState())) : Core {
    val calls = mutableListOf<Pair<String, JsonObject>>()
    val answers = mutableMapOf<String, (JsonObject) -> JsonElement>()
    var on: suspend (String, JsonObject) -> Unit = { _, _ -> }

    override suspend fun call(op: String, args: JsonObject): JsonElement {
        calls += op to args
        on(op, args)
        return answers[op]?.invoke(args) ?: JsonNull
    }

    override suspend fun awaitState(revision: Long, patienceMs: Long) = state.first { it.revision != revision }

    fun sent(vararg ops: String) = calls.filter { it.first in ops }.map { it.first to it.second["target"]?.jsonPrimitive?.contentOrNull }
}

class FakeWaker(override var installed: Boolean = true) : Waker {
    val did = mutableListOf<String>()
    var onHold: suspend () -> Unit = {}
    var onPress: suspend () -> Unit = {}
    override suspend fun hold() { did += "hold"; onHold() }
    override suspend fun press() { did += "press"; onPress() }
    override suspend fun release() { did += "release" }
}

class FakeLocal : LocalPlayer {
    override val now = MutableStateFlow<Now?>(null)
    override fun play(songs: List<LocalSong>, index: Int, shuffle: Boolean) {
        val s = songs[index]
        now.value = Now(Song(s.uri, s.title, s.artist, s.image), local = true, playing = true, durationMs = s.durationMs)
    }
    override fun setPaused(paused: Boolean) { now.value = now.value?.copy(playing = !paused) }
    override fun seek(ms: Long) { now.value = now.value?.copy(positionMs = ms) }
    override fun next() {}
    override fun previous() {}
    override fun skipTo(uri: String) {}
    override fun setShuffle(on: Boolean) { now.value = now.value?.copy(shuffle = on) }
    override fun setRepeat(mode: Repeat) { now.value = now.value?.copy(repeat = mode) }
}

class FakeMemory(override val names: List<String> = listOf("Ana’s phone", "Pixel 9"), override var deviceId: String? = null) : PhoneMemory

val HERE = Device("here", "Pixel 9", "phone", "Pixel 9")
val DESK = Device("desk", "Desk", "computer")
