package app.mystify.android

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.mystify.android.core.AlbumPage
import app.mystify.android.core.ArtistPage
import app.mystify.android.core.Core
import app.mystify.android.core.Home
import app.mystify.android.core.Library
import app.mystify.android.core.LoginCode
import app.mystify.android.core.Lyrics
import app.mystify.android.core.PlaylistPage
import app.mystify.android.core.Problem
import app.mystify.android.core.Profile
import app.mystify.android.core.SearchResults
import app.mystify.android.core.Track
import app.mystify.android.core.get
import app.mystify.android.core.run
import app.mystify.android.play.LocalSong
import app.mystify.android.play.Now
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

const val LIKED = "spotify:collection:tracks"
const val LOCAL = "mystify:local"

sealed interface Load<out T> {
    data object Loading : Load<Nothing>
    data class Ready<T>(val value: T) : Load<T>
    data class Failed(val label: String) : Load<Nothing>
}

enum class Tab { HOME, SEARCH, LIBRARY }

sealed interface Route {
    data class Root(val tab: Tab) : Route
    /** A playlist, an album, an artist, Liked Songs or the files of this phone. */
    data class Page(val uri: String, val title: String = "") : Route
    data class Folder(val uri: String, val title: String) : Route
}

/** A playlist, an album or Liked Songs. */
data class Collection(
    val uri: String,
    val kind: String,
    val title: String,
    val by: String,
    val byUri: String?,
    val detail: String,
    val image: String?,
    val color: Long?,
    val tracks: List<Track>,
    val uids: List<String>,
)

sealed interface Account {
    data object Checking : Account
    data class SignedOut(val code: LoginCode? = null, val busy: Boolean = false, val problem: String? = null) : Account
    data object SignedIn : Account
}

/** What the menu of a song needs to know about it. */
data class MenuSong(val uri: String, val title: String, val artist: String, val image: String?, val albumUri: String, val artistUri: String)

class MystifyModel(private val services: Services) : ViewModel() {
    private val core: Core = services.core
    val playback = services.playback

    var account by mutableStateOf<Account>(Account.Checking); private set
    var tab by mutableStateOf(Tab.HOME); private set
    private val stacks = Tab.entries.associateWith { mutableStateListOf<Route>(Route.Root(it)) }
    val stack: SnapshotStateList<Route> get() = stacks.getValue(tab)

    private val pages = mutableStateMapOf<String, Load<Any>>()
    private val saved = mutableStateMapOf<String, Boolean>()
    var profile by mutableStateOf<Profile?>(null); private set
    var query by mutableStateOf(""); private set
    var results by mutableStateOf<Load<SearchResults>?>(null); private set
    var facet by mutableStateOf(""); private set
    var refreshing by mutableStateOf(false); private set
    var localSongs by mutableStateOf<List<LocalSong>?>(null); private set

    /** The label of the last problem, until the interface has shown it. */
    var problem by mutableStateOf<String?>(null)
    /** Something that worked, as a sentence. */
    var note by mutableStateOf<String?>(null)

    private var login: Job? = null
    private var search: Job? = null
    private var onScreen = false

    init {
        viewModelScope.launch {
            val signedIn = try {
                core.get<Boolean>("start")
            } catch (_: Problem) {
                false
            }
            if (signedIn) enter() else account = Account.SignedOut()
        }
        viewModelScope.launch {
            playback.now.map { it?.takeIf { n -> !n.local }?.song?.uri }.distinctUntilChanged().collect { it?.let { uri -> checkSaved(uri) } }
        }
        viewModelScope.launch {
            playback.connect.map { it.status }.distinctUntilChanged().collect { if (it == "signed_out") signedOut() }
        }
    }

    fun visible(on: Boolean) {
        onScreen = on
        if (account != Account.SignedIn) return
        if (on) services.watch.start() else services.watch.stop()
    }

    private fun enter() {
        account = Account.SignedIn
        if (onScreen) services.watch.start()
        attempt(quiet = true) { profile = core.get("profile") }
    }

    // Login

    fun signIn(open: (String) -> Boolean) {
        login?.cancel()
        account = Account.SignedOut(busy = true)
        login = viewModelScope.launch {
            try {
                val code = core.get<LoginCode>("login_start")
                account = Account.SignedOut(code)
                open(code.url)
                var wait = code.interval
                val until = System.currentTimeMillis() + code.expiresIn * 1000
                while (System.currentTimeMillis() < until) {
                    delay(wait * 1000)
                    when (val status = core.get<String>("login_poll", "device_code" to code.deviceCode)) {
                        "approved" -> return@launch enter()
                        "slow_down" -> wait += 5
                        "pending" -> {}
                        else -> throw Problem("login_$status")
                    }
                }
                throw Problem("login_expired")
            } catch (e: Problem) {
                account = Account.SignedOut(problem = e.label)
            }
        }
    }

    fun cancelSignIn() {
        login?.cancel()
        account = Account.SignedOut()
    }

    fun signOut() {
        viewModelScope.launch {
            try {
                core.run("logout")
            } catch (_: Problem) {
            }
            signedOut()
        }
    }

    private fun signedOut() {
        if (account != Account.SignedIn) return
        services.watch.forget()
        pages.clear()
        saved.clear()
        stacks.forEach { (tab, stack) -> stack.clear(); stack += Route.Root(tab) }
        tab = Tab.HOME
        profile = null
        query = ""
        results = null
        account = Account.SignedOut()
    }

    // Navigation

    /** The tab that is already open goes back to its start. */
    fun select(to: Tab) {
        if (to == tab) while (stack.size > 1) stack.removeAt(stack.lastIndex)
        tab = to
    }

    fun open(route: Route) {
        if (stack.last() != route) stack += route
    }

    fun openUri(uri: String, title: String = "") {
        if (listOf("playlist", "album", "artist", "collection").any { uri.startsWith("spotify:$it:") } || uri.endsWith(":collection")) {
            open(Route.Page(if (uri.endsWith(":collection")) LIKED else uri, title))
        } else {
            problem = "not_in_app"
        }
    }

    val canGoBack get() = stack.size > 1 || tab != Tab.HOME

    fun back() {
        if (stack.size > 1) stack.removeAt(stack.lastIndex) else tab = Tab.HOME
    }

    // Pages

    @Suppress("UNCHECKED_CAST")
    fun home() = page("home:$facet") { core.get<Home>("home", "facet" to facet) } as Load<Home>

    fun chooseFacet(id: String) {
        facet = if (facet == id) "" else id
    }

    @Suppress("UNCHECKED_CAST")
    fun library(folder: String = "") = page("library:$folder") { core.get<Library>("library", "uri" to folder) } as Load<Library>

    @Suppress("UNCHECKED_CAST")
    fun artist(uri: String) = page(uri) { core.get<ArtistPage>("artist", "uri" to uri) } as Load<ArtistPage>

    @Suppress("UNCHECKED_CAST")
    fun lyrics(uri: String) = page("lyrics:$uri") { core.get<Lyrics>("lyrics", "uri" to uri) } as Load<Lyrics>

    @Suppress("UNCHECKED_CAST")
    fun collection(uri: String) = page(uri) {
        if (uri.startsWith("spotify:album:")) {
            val a = core.get<AlbumPage>("album", "uri" to uri)
            checkSaved(uri)
            Collection(uri, "Album", a.title, a.artistNames, a.artists.firstOrNull()?.uri, songs(a.tracks.size, a.totalMs, a.year), a.art.pick(640), a.color, a.tracks, emptyList())
        } else {
            val p = if (uri == LIKED) core.get<PlaylistPage>("liked") else core.get<PlaylistPage>("playlist", "uri" to uri)
            if (uri != LIKED) checkSaved(uri)
            Collection(uri, if (uri == LIKED) "" else "Playlist", if (uri == LIKED) "Liked Songs" else p.title, p.owner, null, songs(p.tracks.size, p.totalMs), p.art.pick(640), p.color, p.tracks, p.uids)
        }
    } as Load<Collection>

    private val loading = mutableSetOf<String>()

    /** What is known of a page. Asking for one that is not loaded yet starts to load it. */
    private fun page(key: String, load: suspend () -> Any): Load<Any> {
        val known = pages[key]
        if (known == null && loading.add(key)) viewModelScope.launch(Dispatchers.Main) { fetch(key, load) }
        loaders[key] = load
        return known ?: Load.Loading
    }

    private val loaders = mutableMapOf<String, suspend () -> Any>()

    private suspend fun fetch(key: String, load: suspend () -> Any) {
        try {
            pages[key] = Load.Ready(load())
        } catch (e: Problem) {
            if (e.label == "signed_out") signedOut()
            // What is already on screen is better than an error.
            else if (pages[key] is Load.Ready) problem = e.label
            else pages[key] = Load.Failed(e.label)
        } finally {
            loading -= key
        }
    }

    private fun currentKey() = when (val r = stack.last()) {
        is Route.Page -> r.uri
        is Route.Folder -> "library:${r.uri}"
        is Route.Root -> when (r.tab) {
            Tab.HOME -> "home:$facet"
            Tab.LIBRARY -> "library:"
            Tab.SEARCH -> null
        }
    }

    fun refresh() {
        val key = currentKey() ?: return
        val load = loaders[key] ?: return
        viewModelScope.launch {
            refreshing = true
            fetch(key, load)
            refreshing = false
        }
    }

    fun retry() {
        currentKey()?.let { pages.remove(it) }
    }

    fun search(text: String) {
        query = text
        search?.cancel()
        val wanted = text.trim()
        if (wanted.isEmpty()) {
            results = null
            return
        }
        search = viewModelScope.launch {
            delay(300)
            if (results !is Load.Ready) results = Load.Loading
            results = try {
                Load.Ready(core.get<SearchResults>("search", "query" to wanted))
            } catch (e: Problem) {
                Load.Failed(e.label)
            }
        }
    }

    fun loadLocalSongs() {
        viewModelScope.launch { localSongs = services.localSongs() }
    }

    // Actions

    /** Runs something the listener asked for and shows what went wrong. */
    private fun attempt(quiet: Boolean = false, work: suspend () -> Unit) {
        viewModelScope.launch {
            try {
                work()
            } catch (e: Problem) {
                if (e.label == "signed_out") signedOut() else if (!quiet) problem = e.label
            }
        }
    }

    fun play(context: String = "", track: Track? = null, uid: String = "", shuffle: Boolean? = null) {
        if (track?.playable == false) {
            problem = "unavailable"
            return
        }
        attempt { playback.play(context, track?.uri.orEmpty(), uid, shuffle) }
    }

    fun control(work: suspend app.mystify.android.play.Playback.() -> Unit) = attempt { playback.work() }

    fun isSaved(uri: String) = saved[uri] == true

    private fun checkSaved(uri: String) = attempt(quiet = true) {
        if (uri !in saved) saved += core.get<Map<String, Boolean>>("saved", "uris" to listOf(uri))
    }

    fun menuOpened(uri: String) = checkSaved(uri)

    fun toggleSaved(uri: String) {
        val on = !isSaved(uri)
        saved[uri] = on
        attempt {
            try {
                core.run("save", "uris" to listOf(uri), "on" to on)
                if (uri.startsWith("spotify:track:")) pages.remove(LIKED) else pages.remove("library:")
            } catch (e: Problem) {
                saved[uri] = !on
                throw e
            }
        }
    }

    fun addToPlaylist(playlist: String, name: String, song: String) = attempt {
        core.run("add_to_playlist", "uri" to playlist, "uris" to listOf(song))
        pages.remove(playlist)
        note = "Added to $name"
    }

    fun queue(uri: String, next: Boolean) = attempt {
        playback.queue(uri, next)
        note = if (next) "Plays next" else "Added to the queue"
    }

    fun menuOf(now: Now) = MenuSong(now.song.uri, now.song.title, now.song.artist, now.song.image, now.albumUri, now.artistUri)
}

private fun songs(count: Int, ms: Long, year: String = ""): String {
    val minutes = ms / 60_000
    val time = if (minutes >= 60) "${minutes / 60} h ${minutes % 60} min" else "$minutes min"
    return listOf(year, if (count == 1) "1 song" else "$count songs", time).filter { it.isNotEmpty() }.joinToString(" • ")
}
