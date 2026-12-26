package app.mystify.android.core

import android.content.Context
import java.util.Locale
import java.util.TimeZone
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNamingStrategy
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.decodeFromJsonElement

/** The functions of `crates/mystify-mobile/src/lib.rs`. */
internal object Native {
    external fun init(folder: String, key: ByteArray, language: String, zone: String)
    external fun call(op: String, args: String): String
    external fun awaitState(revision: Long, patienceMs: Long): String
}

/** Something went wrong. [label] is one of the fixed words the Rust side uses, see `Words.kt`. */
class Problem(val label: String) : Exception(label)

@OptIn(ExperimentalSerializationApi::class)
val json = Json {
    ignoreUnknownKeys = true
    coerceInputValues = true
    namingStrategy = JsonNamingStrategy.SnakeCase
}

/** Everything that talks to Spotify. */
interface Core {
    suspend fun call(op: String, args: JsonObject = JsonObject(emptyMap())): JsonElement

    /** Waits for a Connect state other than [revision]. Null while signed out. */
    suspend fun awaitState(revision: Long, patienceMs: Long): ConnectState?
}

suspend inline fun <reified T> Core.get(op: String, vararg args: Pair<String, Any?>): T {
    val answer = call(op, args(*args))
    return try {
        json.decodeFromJsonElement(answer)
    } catch (_: IllegalArgumentException) {
        // Spotify changed something. That must not take the app down.
        throw Problem("failed")
    }
}

suspend fun Core.run(op: String, vararg args: Pair<String, Any?>) {
    call(op, args(*args))
}

fun args(vararg pairs: Pair<String, Any?>) = JsonObject(pairs.associate { (k, v) -> k to element(v) })

private fun element(v: Any?): JsonElement = when (v) {
    null -> JsonNull
    is Boolean -> JsonPrimitive(v)
    is Number -> JsonPrimitive(v)
    is List<*> -> buildJsonArray { v.forEach { add(element(it)) } }
    else -> JsonPrimitive(v.toString())
}

class NativeCore(context: Context, scope: CoroutineScope) : Core {
    private val ready = CompletableDeferred<Unit>()
    private val watching = Dispatchers.IO.limitedParallelism(1)

    init {
        scope.launch(Dispatchers.IO) {
            try {
                System.loadLibrary("mystify_mobile")
                Native.init(context.filesDir.path, KeyVault(context).key(), Locale.getDefault().toLanguageTag(), TimeZone.getDefault().id)
                ready.complete(Unit)
            } catch (e: Throwable) {
                ready.completeExceptionally(Problem("failed"))
            }
        }
    }

    override suspend fun call(op: String, args: JsonObject): JsonElement {
        ready.await()
        val answer = withContext(Dispatchers.IO) { json.parseToJsonElement(Native.call(op, args.toString())) } as JsonObject
        (answer["err"] as? JsonPrimitive)?.let { throw Problem(it.content) }
        return answer["ok"] ?: JsonNull
    }

    override suspend fun awaitState(revision: Long, patienceMs: Long): ConnectState? {
        ready.await()
        return withContext(watching) { json.decodeFromString<ConnectState?>(Native.awaitState(revision, patienceMs)) }
    }
}
