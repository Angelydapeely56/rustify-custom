package app.mystify.android.ui

/** What a problem is called on screen. The labels come from the Rust side and from `play`. */
fun words(label: String) = when (label) {
    "offline" -> "No connection. Check your internet and try again."
    "signed_out" -> "Your login has ended. Sign in again."
    "denied" -> "Spotify does not allow this for your account."
    "rate_limited" -> "Spotify wants a short break. Try again in a minute."
    "not_found" -> "This is no longer on Spotify."
    "connecting" -> "Still connecting to Spotify. Try again in a moment."
    "no_device" -> "Nothing is playing. Choose a song first."
    "device_gone" -> "That device is no longer available."
    "unavailable" -> "This song is not available."
    "not_in_app" -> "Mystify for Android cannot open this yet."
    "login_expired" -> "The code has expired. Start again to get a new one."
    "login_denied" -> "The sign-in was declined."
    else -> "That didn’t work. Try again."
}

/** Whole numbers with separators, such as 1,204,331. */
fun count(n: Long) = "%,d".format(n)

fun time(ms: Long): String {
    val s = ms.coerceAtLeast(0) / 1000
    return if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
}
