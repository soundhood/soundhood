package com.mgmat.soundhood.ytdl

import java.text.Normalizer

/**
 * Which files of its folder a download brought: the audio names that were not there before yt-dlp started and are
 * no older than that (a song moved in or put back meanwhile keeps its older time), and those yt-dlp itself says it
 * wrote (a download over a name that was there). File times alone do not say it: a song the app rewrote just before
 * or during the download has a new time too.
 *
 * Pure, and the same rule as the desktop's (core/src/ytdlp/files.rs, which has the tests), without what that does
 * about the letters a Windows console loses; a test in tools/ holds the two lists of lines together.
 */
object DownloadFiles {
  /** How yt-dlp names a file it wrote, or found there already: what stands before and after the path. */
  private val SAYS = listOf(
    "[download] Destination: " to "",
    "[download] " to " has already been downloaded",
    "[ExtractAudio] Destination: " to "",
    "[ExtractAudio] Not converting audio " to "; file is already in target format m4a",
    "[Metadata] Adding metadata to \"" to "\"",
    "[EmbedThumbnail] mutagen: Adding thumbnail to \"" to "\"",
    "[EmbedThumbnail] ffmpeg: Adding thumbnail to \"" to "\"",
  )

  /** The name of the file a line of yt-dlp's output says was written. */
  fun writtenName(output: String): String? {
    val line = output.trimEnd('\r', '\n')
    for ((before, after) in SAYS) {
      if (line.length < before.length + after.length) continue
      if (!line.startsWith(before) || !line.endsWith(after)) continue
      val path = line.substring(before.length, line.length - after.length)
      return path.substringAfterLast('/').ifEmpty { null }
    }
    return null
  }

  /** A name as names are compared: the same letters, whatever their case or Unicode form. */
  private fun key(name: String) = Normalizer.normalize(name, Normalizer.Form.NFC).lowercase()

  fun keys(names: List<String>): Set<String> = names.map { key(it) }.toSet()

  /**
   * Those of `now` (the folder's audio names and their times) that are the download's. `before` as [keys] made it,
   * `since` the time of that.
   */
  fun claimed(before: Set<String>, since: Long, now: Map<String, Long>, said: List<String>): Set<String> {
    val named = keys(said)
    // A little less, for the steps file times come in.
    return now.filter { (name, at) -> key(name) in named || (key(name) !in before && at >= since - 5000) }.keys
  }
}
