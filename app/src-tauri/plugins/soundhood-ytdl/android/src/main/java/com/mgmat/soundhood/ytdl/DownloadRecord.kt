package com.mgmat.soundhood.ytdl

import java.io.File
import java.io.IOException

/**
 * The songs one link has brought, as yt-dlp's download archive names them: the next try of a link YouTube refused half
 * way leaves them alone. The file lives only while yt-dlp runs; the page keeps the lines between the tries. The same as
 * the desktop's (core/src/ytdlp/record.rs, which has the tests).
 */
object DownloadRecord {
  private val LINE = Regex("[!-~]+ [!-~]+")

  /** Null when it cannot be written: the download goes on as one with no record. */
  fun begin(cacheDir: File, done: List<String>): File? = try {
    File(cacheDir, "download-record.txt").apply { writeText(done.filter(LINE::matches).joinToString("") { "$it\n" }) }
  } catch (_: IOException) {
    null
  }

  fun read(file: File): List<String> = try {
    file.readLines().filter(LINE::matches)
  } catch (_: IOException) {
    emptyList()
  }
}
