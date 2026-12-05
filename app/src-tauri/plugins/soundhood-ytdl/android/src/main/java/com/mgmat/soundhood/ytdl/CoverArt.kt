package com.mgmat.soundhood.ytdl

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.util.Log
import java.io.FileInputStream

/** The cover picture inside a song's file, small enough for Android's media controls. Reads only. */
object CoverArt {
  private const val TAG = "SoundhoodPlayback"

  /** Twice the size the controls need is enough; a decoded picture stays at or under this. */
  private const val MAX_SIDE = 768

  /** Blocking. Null when the file has no picture, or none this phone can read. */
  fun read(path: String): Bitmap? =
    try {
      embedded(path)?.let { decode(it) }
    } catch (e: Throwable) {
      // A file being rewritten, a damaged picture, too little memory: the controls do without.
      Log.w(TAG, "no cover: ${e.javaClass.simpleName}")
      null
    }

  private fun embedded(path: String): ByteArray? {
    val tags = MediaMetadataRetriever()
    try {
      // The open file, not its name: given a name, Android takes what is before a ":" for an address.
      FileInputStream(path).use { tags.setDataSource(it.fd) }
      return tags.embeddedPicture
    } finally {
      tags.release()
    }
  }

  private fun decode(bytes: ByteArray): Bitmap? {
    val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
    if (size.outWidth <= 0 || size.outHeight <= 0) return null
    var sample = 1
    while (maxOf(size.outWidth, size.outHeight) / sample > MAX_SIDE) sample *= 2
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
  }
}
