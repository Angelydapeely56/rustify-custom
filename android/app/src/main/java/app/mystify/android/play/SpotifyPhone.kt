package app.mystify.android.play

import app.mystify.android.core.ConnectState
import app.mystify.android.core.Core
import app.mystify.android.core.Device
import app.mystify.android.core.Problem
import app.mystify.android.core.run
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/** What this phone goes by, and which Connect device it turned out to be. */
interface PhoneMemory {
    val names: List<String>
    var deviceId: String?
}

/**
 * The Spotify app on this phone as a Connect device.
 *
 * A phone that cannot be told apart is never used: it could be someone else's in the same account.
 */
class SpotifyPhone(
    private val core: Core,
    private val waker: Waker,
    private val state: StateFlow<ConnectState>,
    private val memory: PhoneMemory,
) {
    fun find(devices: List<Device> = state.value.devices): Device? {
        devices.find { it.id == memory.deviceId }?.let { return it }
        return devices.filter { it.kind == "phone" || it.kind == "tablet" }
            .filter { d -> memory.names.any { it.equals(d.name, true) || it.equals(d.model, true) } }
            .singleOrNull()
    }

    fun remember(device: Device) {
        memory.deviceId = device.id
    }

    /** Returns the device, and wakes Spotify first when it is not there or [asleep]. */
    suspend fun ready(asleep: Boolean = false): Device {
        if (!asleep) find()?.let { return it }
        if (!waker.installed) throw Problem("spotify_missing")
        val before = state.value.devices.map { it.id }.toSet()
        waker.hold()
        if (asleep) delay(SETTLE_MS)
        appears(before, HOLD_MS)?.let { return it }
        waker.press()
        appears(before, PRESS_MS)?.let { return it }
        throw Problem(if (state.value.devices.any { it.kind == "phone" || it.kind == "tablet" }) "which_phone" else "spotify_asleep")
    }

    suspend fun release() = waker.release()

    /** Waits for this phone. A single phone that was not there before the wake-up has to be it. */
    private suspend fun appears(before: Set<String>, patience: Long): Device? {
        fun look(s: ConnectState) =
            find(s.devices) ?: s.devices.filter { it.id !in before && (it.kind == "phone" || it.kind == "tablet") }.singleOrNull()
        return withTimeoutOrNull(patience) {
            while (true) {
                val found = look(state.value) ?: withTimeoutOrNull(LOOK_MS) { state.first { look(it) != null } }?.let(::look)
                if (found != null) return@withTimeoutOrNull found
                // New devices are pushed, but a push can get lost.
                try {
                    core.run("refresh")
                } catch (_: Problem) {
                }
            }
            @Suppress("UNREACHABLE_CODE") null
        }?.also(::remember)
    }

    private companion object {
        const val SETTLE_MS = 2_000L
        const val LOOK_MS = 1_500L
        const val HOLD_MS = 8_000L
        const val PRESS_MS = 6_000L
    }
}
