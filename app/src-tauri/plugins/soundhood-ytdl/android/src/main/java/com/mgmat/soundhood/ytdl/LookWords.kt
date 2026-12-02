package com.mgmat.soundhood.ytdl

/**
 * What rclone may be asked for "Check Proton Drive": a list, and nothing else. The Rust side puts the words
 * together (src/look.rs); this is the second lock, right before rclone starts. A test there holds the two
 * lists of words together.
 *
 * Pure, like [LookWatch]: no Android in it.
 */
object LookWords {
  const val FOLDER = "proton:Music"

  private val WHOLE = listOf(
    "-R", "--files-only", "--no-mimetype", "--hash-type", "sha1",
    "--filter", "+ /_Soundhood/journal/**", "--filter", "+ /_Soundhood/parcels/**", "--filter", "- /_Soundhood/**",
  )
  private val ONE_LEVEL = listOf("--files-only", "--no-mimetype")
  private val GENTLE = listOf(
    "--transfers", "2", "--checkers", "2", "--tpslimit", "4", "--tpslimit-burst", "8",
    "--retries", "1", "--low-level-retries", "10", "--use-json-log", "--stats", "2s",
  )

  /** Only these two lists: the whole music folder, or one folder in it. */
  fun allowed(words: List<String>): Boolean {
    if (words.size < 2 || words[0] != "lsjson") return false
    val rest = words.drop(2)
    if (rest == WHOLE + GENTLE) return words[1] == FOLDER
    if (rest != ONE_LEVEL + GENTLE || !words[1].startsWith("$FOLDER/")) return false
    return words[1].removePrefix("$FOLDER/").split('/').none { it.isEmpty() || it == "." || it == ".." }
  }
}

/** When a running look is ended, and why it ended: "exited" by itself, "stopped" by Cancel, or "silent". */
class LookWatch(private val silentMs: Long = 10 * 60_000L, private val forceMs: Long = 10_000L) {
  enum class Act { WAIT, STOP, FORCE }

  var end = "exited"
    private set
  private var last = -1L
  private var bytes = -1L
  private var quiet = 0L
  private var asked = 0L

  /**
   * Called about twice a second with the time, the bytes the relay has passed on so far, and whether Cancel was
   * pressed. A longer gap means the phone put the app to sleep: rclone slept too, so it does not count as
   * silence.
   */
  fun step(now: Long, seen: Long, cancelled: Boolean): Act {
    val gap = if (last < 0) 0 else (now - last).coerceIn(0, 2_000)
    last = now
    quiet = if (seen == bytes) quiet + gap else 0
    bytes = seen
    if (end != "exited") {
      asked += gap
      return if (asked >= forceMs) Act.FORCE else Act.WAIT
    }
    end = if (cancelled) "stopped" else if (quiet >= silentMs) "silent" else return Act.WAIT
    return Act.STOP
  }
}
