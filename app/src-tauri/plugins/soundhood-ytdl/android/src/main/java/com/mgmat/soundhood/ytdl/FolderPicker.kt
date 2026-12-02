package com.mgmat.soundhood.ytdl

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.Settings
import app.tauri.plugin.JSObject

/**
 * Android's folder picker: the screens it needs and what it said. Which path on the phone that is, and
 * what is refused, is decided in Rust (src/folder.rs, with the tests).
 */
object FolderPicker {
  private const val STORAGE = "com.android.externalstorage.documents"

  /** The picker, open at `start`: an id of Android's own storage, "" = where it was last. */
  fun screen(start: String) = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
    if (start.isNotEmpty() && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      putExtra(DocumentsContract.EXTRA_INITIAL_URI, DocumentsContract.buildDocumentUri(STORAGE, start))
    }
  }

  /** Soundhood may read the folder's path. Before Android 11 there is nothing the app asks for. */
  fun mayReadFiles() =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.R || Environment.isExternalStorageManager()

  /** Where all-files access is given: the same two screens MainActivity asks on when the app starts. */
  fun accessScreens(packageName: String): List<Intent> {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return emptyList()
    return listOf(
      Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:$packageName")),
      Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION),
    )
  }

  /** How it ended, for the Rust side: "picked" (with `tree`), "closed", "noPicker" or "noAccess". */
  fun answer(end: String, tree: Uri? = null) = JSObject().apply {
    put("end", end)
    if (tree != null) {
      put("authority", tree.authority ?: "")
      put("treeId", try { DocumentsContract.getTreeDocumentId(tree) } catch (e: IllegalArgumentException) { "" })
      @Suppress("DEPRECATION")
      put("storage", Environment.getExternalStorageDirectory().absolutePath)
    }
  }
}
