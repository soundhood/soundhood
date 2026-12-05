package com.mgmat.soundhood.ytdl

import android.app.Activity
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.View
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.yausername.ffmpeg.FFmpeg
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLException
import com.yausername.youtubedl_android.YoutubeDLRequest
import java.io.File
import kotlin.concurrent.thread

@InvokeArg
class DownloadArgs {
  lateinit var url: String
  lateinit var outDir: String
  var playlist: Boolean = false
  var id: String = "dl"
  /** The songs this link brought already, as yt-dlp's record names them: left alone. null = no record is kept. */
  var done: List<String>? = null
}

@InvokeArg
class ProtonLoginArgs {
  lateinit var username: String
  lateinit var password: String
  var twofa: String = ""
  var mailboxPassword: String = ""
}

@InvokeArg
class ProtonLookArgs {
  /** Which check; a Cancel names the same one. */
  var run: Long = 0
  /** rclone's words, as the Rust side worked them out (src/look.rs). */
  var words: List<String> = emptyList()
}

@InvokeArg
class PickFolderArgs {
  /** Where the picker opens, as Rust worked it out (src/folder.rs); "" = where it was last. */
  var start: String = ""
}

@InvokeArg
class KeepScreenOnArgs {
  var on: Boolean = false
}

@InvokeArg
class PlaybackArgs {
  /** "playing", "paused", "loading" (the next song is on its way) or "none". */
  var state: String = "none"
  var title: String = ""
  var artist: String = ""
  var album: String = ""
  /** The song's file: its cover is read from it. */
  var path: String = ""
  /** Seconds; 0 = unknown. */
  var duration: Double = 0.0
  var position: Double = 0.0
}

@InvokeArg
class CancelArgs {
  lateinit var id: String
}

/**
 * yt-dlp on the phone. youtubedl-android ships python + yt-dlp + ffmpeg (+ quickjs as the JS runtime
 * YouTube needs) as native libs; it adds --js-runtimes and --ffmpeg-location itself.
 * The options mirror the desktop sidecar call in lib.rs so both ends name files the same way.
 */
private const val TAG = "SoundhoodYtdl"

/** How long a press on Android's media controls keeps a hidden page awake: time to load a song. */
private const val PAGE_AWAKE_MS = 10_000L

@TauriPlugin
class YtdlPlugin(private val activity: Activity) : Plugin(activity) {
  @Volatile private var ready = false
  @Volatile private var initError: String? = null
  private val initLock = Object()

  private val main = Handler(Looper.getMainLooper())
  private var page: WebView? = null
  private var resumed = false
  private val hidePage = Runnable {
    val view = page
    if (view != null && !onScreen(view)) {
      view.dispatchWindowVisibilityChanged(view.windowVisibility)
      view.onPause()
    }
  }

  /**
   * A page that is hidden and silent for some minutes is put to sleep by the WebView: whatever is sent
   * to it waits until the app is opened. So before a press is handed to it, the page is told it is
   * visible for a moment; once it plays, its sound keeps it awake.
   */
  private fun wakePage() {
    val view = page ?: return
    if (onScreen(view)) return
    view.onResume()
    view.dispatchWindowVisibilityChanged(View.VISIBLE)
    main.removeCallbacks(hidePage)
    main.postDelayed(hidePage, PAGE_AWAKE_MS)
  }

  /**
   * The app is open in front of the user. The window is asked too: the plugin is loaded after the
   * app's first onResume, which it therefore never hears of, and a page hidden by mistake stops
   * drawing while its music plays on.
   */
  private fun onScreen(view: WebView) = resumed || view.windowVisibility == View.VISIBLE

  @Deprecated("Tauri's newer overload takes an AppCompatActivity, which this module does not see")
  override fun onResume() {
    resumed = true
    main.removeCallbacks(hidePage)
  }

  @Deprecated("Tauri's newer overload takes an AppCompatActivity, which this module does not see")
  override fun onPause() {
    resumed = false
  }

  override fun load(webView: WebView) {
    page = webView
    // A press on Android's media controls goes to the page, which holds the player and the queue.
    PlaybackService.onAsk = { what, positionMs ->
      wakePage()
      trigger("media", JSObject().apply {
        put("action", what)
        if (positionMs != null) put("position", positionMs / 1000.0)
      })
    }
    // Unpacking python on first run takes a few seconds, so never on the UI thread.
    thread(name = "ytdl-init") { ensureInit() }
  }

  private fun ensureInit(): String? {
    synchronized(initLock) {
      if (ready) return null
      try {
        val ctx = activity.applicationContext
        Log.i(TAG, "init: unpacking python/yt-dlp/ffmpeg if needed")
        YoutubeDL.getInstance().init(ctx)
        FFmpeg.getInstance().init(ctx)
        ready = true
        initError = null
        Log.i(TAG, "init: ready, yt-dlp " + (try { YoutubeDL.getInstance().version(ctx) } catch (e: Throwable) { "?" }))
      } catch (e: Throwable) {
        initError = e.message ?: e.toString()
        Log.e(TAG, "init failed", e)
      }
      return initError
    }
  }

  private fun isAudio(f: File): Boolean {
    val ext = f.name.substringAfterLast('.', "").lowercase()
    return ext in setOf("m4a", "mp3", "opus", "ogg", "oga", "flac", "wav", "aac", "webm", "mp4")
  }

  /** The audio files directly in `dir`. */
  private fun audioIn(dir: File): List<File> = dir.listFiles()?.filter { it.isFile && isAudio(it) } ?: emptyList()

  private fun emit(event: String, obj: JSObject) {
    activity.runOnUiThread { trigger(event, obj) }
  }

  @Command
  fun download(invoke: Invoke) {
    val args = invoke.parseArgs(DownloadArgs::class.java)
    // Only a web link reaches yt-dlp: never an option such as --exec, a local file or another
    // scheme (the link may come from a share or the synced queue file). And never an output folder
    // with a ".." segment, which would land files outside the library.
    // Whole channels are refused in Rust before this runs (src/commands.rs check_download, with the
    // core's is_channel_link, the rule the desktop applies): the plugin's `download` command is
    // registered in Rust, so Tauri never routes it here directly. No second, narrower copy here.
    val scheme = args.url.take(8).lowercase()
    if (!(scheme.startsWith("http://") || scheme.startsWith("https://"))) {
      invoke.reject("Not a web link: ${args.url}")
      return
    }
    if (args.outDir.split('/', '\\').any { it == ".." }) {
      invoke.reject("Refusing a download folder with '..': ${args.outDir}")
      return
    }
    Log.i(TAG, "download: ${args.url} -> ${args.outDir} (playlist=${args.playlist})")
    thread(name = "ytdl-download") {
      val err = ensureInit()
      if (err != null) {
        invoke.reject("yt-dlp could not start: $err")
        return@thread
      }
      val outDir = File(args.outDir)
      if (!outDir.exists() && !outDir.mkdirs()) {
        invoke.reject("Cannot create folder ${outDir.absolutePath}")
        return@thread
      }
      // What is there before yt-dlp starts: a song the app rewrites meanwhile is no file of this download.
      val since = System.currentTimeMillis()
      val before = DownloadFiles.keys(audioIn(outDir).map { it.name })
      val said = java.util.Collections.synchronizedSet(HashSet<String>())
      val lines = ArrayDeque<String>()
      val record = args.done?.let { DownloadRecord.begin(activity.cacheDir, it) }
      // What it brought, also when it failed: a playlist link may have brought some.
      fun result(exitCode: Int, log: String): JSObject {
        val files = JSArray()
        val now = audioIn(outDir).associate { it.name to it.lastModified() }
        val mine = DownloadFiles.claimed(before, since, now, said.toList())
        audioIn(outDir)
          .filter { it.name in mine }
          .sortedBy { it.lastModified() }
          .forEach { files.put(it.absolutePath) }
        Log.i(TAG, "download done: exit $exitCode, ${files.length()} file(s)")
        return JSObject().apply {
          put("exitCode", exitCode)
          put("files", files)
          put("log", log)
          put("done", JSArray().apply { record?.let(DownloadRecord::read)?.forEach { put(it) } })
        }
      }
      // A playlist link with one video that is gone (or a Cancel) ends with an error, and the other songs are there:
      // the page is told of them, as on the PC. Nothing came: only the error, as before.
      fun endedEarly(error: String, log: String) {
        val res = result(1, log)
        if (res.getJSONArray("files").length() == 0) invoke.reject(error) else invoke.resolve(res)
      }
      try {
        // Brackets about the video, but not those that name a version (core/src/ytdlp/args.rs TITLE_JUNK).
        val titleJunk = "(?i)\\s*[\\(\\[](?![^\\)\\]]*\\b(live|acoustic|unplugged|sessions?|remix|mix|edit|(?<!video )(?<!audio )version|cover|demo|instrumental|karaoke|dub|bootleg|mashup|extended(?! album))\\b)[^\\)\\]]*\\b(official|lyrics?|audio|visuali[sz]er|4k|hd|hq|music video|video|clip|full album|full song)\\b[^\\)\\]]*[\\)\\]]"
        val mhNameParse = "%(track)s - %(artist)s:(?P<mh_name>(?!NA - ).+ - (?!NA\$).+)"
        // A video's category and its keywords are no genre (core/src/ytdlp/args.rs NO_JUNK_GENRE).
        val noJunkGenre = ":(?P<categories>)(?P<tags>)"
        // Nor is a video's description written into the song (NO_DESCRIPTION there).
        val noDescription = ":(?P<meta_description>)(?P<meta_synopsis>)"
        val req = YoutubeDLRequest(args.url)
        if (args.playlist) req.addOption("--yes-playlist") else req.addOption("--no-playlist")
        record?.let { req.addOption("--download-archive", it.absolutePath) }
        req.addOption("-f", "bestaudio[ext=m4a]/bestaudio")
        // three-argument options go in as raw command words
        req.addCommands(listOf("--replace-in-metadata", "title", titleJunk, ""))
        req.addCommands(listOf("--replace-in-metadata", "title", "\\s{2,}", " "))
        req.addOption("--parse-metadata", mhNameParse)
        req.addCommands(listOf("--parse-metadata", noJunkGenre))
        req.addCommands(listOf("--parse-metadata", noDescription))
        req.addOption("-o", File(outDir, "%(mh_name,title)s.%(ext)s").absolutePath)
        req.addOption("--windows-filenames")
        req.addOption("--trim-filenames", "200")
        req.addOption("--embed-metadata")
        req.addOption("--embed-thumbnail")
        req.addOption("--extract-audio")
        req.addOption("--audio-format", "m4a")
        req.addOption("--no-mtime")
        req.addOption("--newline")
        emit("progress", JSObject().apply { put("id", args.id); put("progress", -1); put("line", "[soundhood] saving into: ${outDir.absolutePath}") })
        // Fail fast and visibly: yt-dlp's warnings/errors go to stderr, which is merged into the
        // progress stream (redirectErrorStream = true) so a stall shows its reason.
        // All of yt-dlp's traffic goes through the in-app proxy: DNS + connections in the app's own
        // network stack (the bare python process could not resolve names on this phone).
        req.addOption("--proxy", "http://127.0.0.1:" + LocalProxy.start())
        req.addOption("--socket-timeout", "20")
        req.addOption("--retries", "3")
        req.addOption("--fragment-retries", "3")
        val resp = YoutubeDL.getInstance().execute(req, args.id, true) { progress, eta, line ->
          if (lines.size > 200) lines.removeFirst()
          lines.addLast(line)
          // One callback may carry several lines.
          line.lineSequence().forEach { one -> DownloadFiles.writtenName(one)?.let { said.add(it) } }
          Log.i(TAG, "yt-dlp: $line")
          emit("progress", JSObject().apply { put("id", args.id); put("progress", progress); put("eta", eta); put("line", line) })
        }
        invoke.resolve(result(resp.exitCode, (lines.joinToString("\n") + "\n" + resp.err).takeLast(6000)))
      } catch (e: YoutubeDL.CanceledException) {
        endedEarly("cancelled", "ERROR: cancelled")
      } catch (e: YoutubeDLException) {
        // yt-dlp's own end with an error.
        Log.e(TAG, "download failed", e)
        val tail = lines.joinToString("\n").takeLast(3000)
        val words = ((e.message ?: e.toString()) + "\n" + tail).take(6000)
        invoke.resolve(result(1, "").apply { put("error", words) })
      } catch (e: Throwable) {
        Log.e(TAG, "download failed", e)
        val tail = lines.joinToString("\n").takeLast(3000)
        val why = e.message ?: e.toString()
        endedEarly((why + "\n" + tail).take(6000), (tail + "\n" + why).takeLast(6000))
      } finally {
        record?.delete()
      }
    }
  }

  @Command
  fun cancel(invoke: Invoke) {
    val args = invoke.parseArgs(CancelArgs::class.java)
    val ok = try { YoutubeDL.getInstance().destroyProcessById(args.id) } catch (e: Throwable) { false }
    invoke.resolve(JSObject().apply { put("cancelled", ok) })
  }

  @Command
  fun ytdlpVersion(invoke: Invoke) {
    thread(name = "ytdl-version") {
      val err = ensureInit()
      if (err != null) { invoke.reject("yt-dlp could not start: $err"); return@thread }
      val v = try { YoutubeDL.getInstance().version(activity.applicationContext) } catch (e: Throwable) { null }
      invoke.resolve(JSObject().apply { put("version", v ?: "unknown") })
    }
  }

  @Command
  fun ytdlpUpdate(invoke: Invoke) {
    thread(name = "ytdl-update") {
      val err = ensureInit()
      if (err != null) { invoke.reject("yt-dlp could not start: $err"); return@thread }
      try {
        val status = YoutubeDL.getInstance().updateYoutubeDL(activity.applicationContext, YoutubeDL.UpdateChannel.STABLE)
        val v = YoutubeDL.getInstance().version(activity.applicationContext) ?: "unknown"
        invoke.resolve(JSObject().apply { put("status", status?.name ?: "UNKNOWN"); put("version", v) })
      } catch (e: Throwable) {
        invoke.reject(e.message ?: e.toString())
      }
    }
  }

  /** Diagnostic: the bundled python talks to the network by itself: DNS, raw TCP, HTTPS. */
  @Command
  fun netcheck(invoke: Invoke) {
    thread(name = "ytdl-netcheck") {
      val err = ensureInit()
      if (err != null) { invoke.reject("yt-dlp could not start: $err"); return@thread }
      try {
        val ctx = activity.applicationContext
        val binDir = File(ctx.applicationInfo.nativeLibraryDir)
        val pyHome = File(File(File(ctx.noBackupFilesDir, "youtubedl-android"), "packages"), "python").resolve("usr")
        val script = """
import socket, time, urllib.request, sys, threading
def step(name, fn, limit=12):
    t = time.time()
    box = {}
    def run():
        try: box["r"] = fn()
        except Exception as e: box["e"] = e
    th = threading.Thread(target=run, daemon=True); th.start(); th.join(limit)
    if th.is_alive(): print(f"{name}: HANGS (> {limit}s, gave up)")
    elif "e" in box: print(f"{name}: FAILED {box['e']!r} ({time.time()-t:.1f}s)")
    else: print(f"{name}: ok {box['r']} ({time.time()-t:.1f}s)")
    sys.stdout.flush()
print("python", sys.version.split()[0]); sys.stdout.flush()
step("via app proxy https youtube", lambda: urllib.request.build_opener(urllib.request.ProxyHandler({"https": "http://127.0.0.1:PROXYPORT", "http": "http://127.0.0.1:PROXYPORT"})).open("https://www.youtube.com/robots.txt", timeout=15).status, 20)
step("dns www.youtube.com", lambda: [a[4][0] for a in socket.getaddrinfo("www.youtube.com", 443)][:3])
step("dns one.one.one.one", lambda: [a[4][0] for a in socket.getaddrinfo("one.one.one.one", 443)][:2])
step("tcp 1.1.1.1:443", lambda: socket.create_connection(("1.1.1.1", 443), timeout=8).close())
step("tcp youtube ipv4", lambda: socket.create_connection(("142.250.184.238", 443), timeout=8).close())
step("https 1.1.1.1", lambda: urllib.request.urlopen("https://1.1.1.1/", timeout=10).status)
step("https youtube robots", lambda: urllib.request.urlopen("https://www.youtube.com/robots.txt", timeout=15).status)
"""
        val t0 = System.currentTimeMillis()
        val javaDns = try { java.net.InetAddress.getAllByName("www.youtube.com").take(3).joinToString { it.hostAddress ?: "?" } } catch (e: Throwable) { "FAILED ${e.message}" }
        Log.i(TAG, "netcheck: java dns www.youtube.com: $javaDns (${System.currentTimeMillis() - t0} ms)")
        // The app's own stack, for comparison: raw TCP to a YouTube address, and a real HTTPS request.
        val t1 = System.currentTimeMillis()
        val javaTcp = try { java.net.Socket().use { it.connect(java.net.InetSocketAddress("142.250.184.238", 443), 8000); "ok" } } catch (e: Throwable) { "FAILED ${e.message}" }
        Log.i(TAG, "netcheck: java tcp youtube ipv4: $javaTcp (${System.currentTimeMillis() - t1} ms)")
        val t2 = System.currentTimeMillis()
        val javaHttps = try {
          val c = java.net.URL("https://www.youtube.com/robots.txt").openConnection() as java.net.HttpURLConnection
          c.connectTimeout = 10000; c.readTimeout = 10000
          val code = c.responseCode; c.disconnect(); "ok $code"
        } catch (e: Throwable) { "FAILED ${e.message}" }
        Log.i(TAG, "netcheck: java https youtube robots: $javaHttps (${System.currentTimeMillis() - t2} ms)")
        val proxyPort = LocalProxy.start()
        val pb = ProcessBuilder(File(binDir, "libpython.so").absolutePath, "-c", script.replace("PROXYPORT", proxyPort.toString()))
        pb.redirectErrorStream(true)
        val env = pb.environment()
        env["PYTHONHOME"] = pyHome.absolutePath
        env["LD_LIBRARY_PATH"] = File(pyHome, "lib").absolutePath
        env["SSL_CERT_FILE"] = File(pyHome, "etc/tls/cert.pem").absolutePath
        env["TMPDIR"] = ctx.cacheDir.absolutePath
        env["PATH"] = (System.getenv("PATH") ?: "") + ":" + binDir.absolutePath
        val proc = pb.start()
        val out = StringBuilder()
        val reader = proc.inputStream.bufferedReader()
        val t = thread(isDaemon = true) {
          try { reader.forEachLine { out.append(it).append('\n'); Log.i(TAG, "netcheck: $it") } } catch (_: Throwable) { /* closed on timeout */ }
        }
        val finished = proc.waitFor(90, java.util.concurrent.TimeUnit.SECONDS)
        if (!finished) { proc.destroyForcibly(); out.append("(timed out after 90 s)\n") }
        t.join(2000)
        invoke.resolve(JSObject().apply { put("output", "app (java) dns www.youtube.com: $javaDns\napp (java) tcp youtube ipv4: $javaTcp\napp (java) https youtube robots: $javaHttps\napp proxy port: $proxyPort\n" + out.toString()) })
      } catch (e: Throwable) {
        Log.e(TAG, "netcheck failed", e)
        invoke.reject(e.message ?: e.toString())
      }
    }
  }

  /** Called by the Rust side only (src/mobile.rs). */
  @Command
  fun vpnState(invoke: Invoke) {
    invoke.resolve(JSObject().apply { put("vpn", Vpn.state(activity.applicationContext)) })
  }

  // ---------- Proton Drive via rclone ----------

  private fun rcloneLine(kind: String, line: String) {
    emit("sync", JSObject().apply { put("kind", kind); put("line", line) })
  }

  @Command
  fun protonStatus(invoke: Invoke) {
    val ctx = activity.applicationContext
    invoke.resolve(JSObject().apply {
      put("bundled", Rclone.isBundled(ctx))
      put("connected", Rclone.isConnected(ctx))
      put("username", Rclone.username(ctx) ?: "")
    })
  }

  @Command
  fun protonLogin(invoke: Invoke) {
    val args = invoke.parseArgs(ProtonLoginArgs::class.java)
    thread(name = "proton-login") {
      val ctx = activity.applicationContext
      var taken = false
      try {
        if (!Rclone.isBundled(ctx)) { invoke.reject("rclone is not bundled in this build"); return@thread }
        if (!Rclone.take()) { invoke.reject(Rclone.TAKEN); return@thread }
        taken = true
        val obscured = Rclone.obscure(ctx, args.password)
        if (obscured.isNullOrEmpty()) { invoke.reject("could not prepare the password (rclone obscure failed)"); return@thread }
        val env = HashMap<String, String>()
        env["RCLONE_CONFIG_PROTON_PASSWORD"] = obscured
        if (args.twofa.isNotBlank()) env["RCLONE_CONFIG_PROTON_2FA"] = args.twofa.trim()
        if (args.mailboxPassword.isNotBlank()) {
          val mb = Rclone.obscure(ctx, args.mailboxPassword)
          if (!mb.isNullOrEmpty()) env["RCLONE_CONFIG_PROTON_MAILBOX_PASSWORD"] = mb
        }
        Rclone.writeBaseConfig(ctx, args.username.trim())
        // A real call: logs in, and on success rclone stores the session tokens in the config file.
        val r = Rclone.run(ctx, listOf("lsd", "${Rclone.REMOTE}:", "--max-depth", "1", "-v"), env, 180) { rcloneLine("login", it) }
        if (r.exitCode != 0) {
          Rclone.forget(ctx)
          invoke.reject("Proton login failed:\n" + r.output.takeLast(3000))
          return@thread
        }
        invoke.resolve(JSObject().apply {
          put("connected", Rclone.isConnected(ctx))
          put("username", args.username.trim())
          put("folders", r.output.lines().filter { it.trim().startsWith("-1") || it.contains(" -1 ") }.joinToString("\n"))
          put("log", r.output.takeLast(4000))
        })
      } catch (e: Throwable) {
        Log.e(TAG, "proton login failed", e)
        invoke.reject(e.message ?: e.toString())
      } finally {
        if (taken) Rclone.release()
      }
    }
  }

  /** One list of Proton Drive, for "Check Proton Drive". Called by the Rust side only (src/mobile.rs). */
  @Command
  fun protonLook(invoke: Invoke) {
    val args = invoke.parseArgs(ProtonLookArgs::class.java)
    thread(name = "proton-look") {
      try {
        val r = Rclone.look(activity.applicationContext, args.run, args.words)
        invoke.resolve(JSObject().apply {
          put("end", r.end)
          put("exitCode", r.exitCode)
          put("millis", r.millis)
          put("list", r.list?.absolutePath ?: "")
          put("log", r.log?.absolutePath ?: "")
        })
      } catch (e: Throwable) {
        Log.e(TAG, "proton look failed", e)
        invoke.reject(e.message ?: e.toString())
      }
    }
  }

  @Command
  fun protonLookStop(invoke: Invoke) {
    Rclone.stopLook(invoke.parseArgs(ProtonLookArgs::class.java).run)
    invoke.resolve(JSObject().apply { put("ok", true) })
  }

  /** Back with nothing left to go back to: the app leaves the screen and is not ended, so the music plays on. */
  @Command
  fun leaveApp(invoke: Invoke) {
    activity.runOnUiThread {
      activity.moveTaskToBack(true)
      invoke.resolve(JSObject().apply { put("ok", true) })
    }
  }

  /** The player started, paused, ended or moved within a song (PlaybackService). */
  @Command
  fun playback(invoke: Invoke) {
    val args = invoke.parseArgs(PlaybackArgs::class.java)
    val now = NowPlaying(
      state = when (args.state) {
        "playing" -> NowPlaying.State.PLAYING
        "paused" -> NowPlaying.State.PAUSED
        "loading" -> NowPlaying.State.LOADING
        else -> NowPlaying.State.NONE
      },
      title = args.title,
      artist = args.artist,
      album = args.album,
      path = args.path,
      durationMs = (args.duration * 1000).toLong().coerceAtLeast(0),
      positionMs = (args.position * 1000).toLong().coerceAtLeast(0),
    )
    activity.runOnUiThread {
      PlaybackService.update(activity.applicationContext, now)
      invoke.resolve(JSObject().apply { put("ok", true) })
    }
  }

  /**
   * The screen stays on while the host rewrites song files (a clean-up, its undo): without it Android
   * would put the app to sleep in the middle. Called by the Rust side only (src/mobile.rs).
   */
  @Command
  fun keepScreenOn(invoke: Invoke) {
    val args = invoke.parseArgs(KeepScreenOnArgs::class.java)
    activity.runOnUiThread {
      val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
      if (args.on) activity.window.addFlags(flag) else activity.window.clearFlags(flag)
      invoke.resolve(JSObject().apply { put("ok", true) })
    }
  }

  // ---------- The music folder ----------

  /** The folder picker, or the question before it, is open. Main thread only. */
  private var picking = false

  /**
   * Android's folder picker. The app works on paths, so all-files access comes first: without it the
   * screen that gives it opens, and the picker by itself when the user comes back with it. No lasting
   * right to the folder is taken. A page that went to sleep behind the picker hears the answer as the
   * app comes back in front; if Android ended the app meanwhile, nothing was chosen.
   */
  @Command
  fun pickFolder(invoke: Invoke) {
    activity.runOnUiThread {
      if (picking) {
        invoke.resolve(FolderPicker.answer("closed"))
      } else {
        picking = true
        if (FolderPicker.mayReadFiles()) openPicker(invoke)
        else show(invoke, FolderPicker.accessScreens(activity.packageName), "accessAnswered", "noAccess")
      }
    }
  }

  private fun openPicker(invoke: Invoke) {
    val start = invoke.parseArgs(PickFolderArgs::class.java).start
    show(invoke, listOf(FolderPicker.screen(start)), "folderPicked", "noPicker")
  }

  /** Opens the first of `screens` this phone has; `none` is the answer when it has none of them. */
  private fun show(invoke: Invoke, screens: List<Intent>, callback: String, none: String) {
    for (screen in screens) {
      try {
        startActivityForResult(invoke, screen, callback)
        return
      } catch (e: Exception) {
        Log.w(TAG, "pickFolder: no screen for ${screen.action}", e)
      }
    }
    picked(invoke, FolderPicker.answer(none))
  }

  private fun picked(invoke: Invoke, answer: JSObject) {
    picking = false
    invoke.resolve(answer)
  }

  @ActivityCallback
  fun accessAnswered(invoke: Invoke, @Suppress("UNUSED_PARAMETER") result: ActivityResult) {
    if (FolderPicker.mayReadFiles()) openPicker(invoke) else picked(invoke, FolderPicker.answer("noAccess"))
  }

  @ActivityCallback
  fun folderPicked(invoke: Invoke, result: ActivityResult) {
    val tree = if (result.resultCode == Activity.RESULT_OK) result.data?.data else null
    picked(invoke, if (tree == null) FolderPicker.answer("closed") else FolderPicker.answer("picked", tree))
  }

  /** The page that plays the music goes with the app's screen; so do the controls. */
  @Deprecated("Tauri's newer overload takes an AppCompatActivity, which this module does not see")
  override fun onDestroy() {
    main.removeCallbacks(hidePage)
    picking = false
    page = null
    PlaybackService.update(activity.applicationContext, NowPlaying(NowPlaying.State.NONE))
  }

  @Command
  fun protonLogout(invoke: Invoke) {
    // Not under a running rclone, which still writes its tokens into that file.
    if (!Rclone.take()) { invoke.reject(Rclone.TAKEN); return }
    try { Rclone.forget(activity.applicationContext) } finally { Rclone.release() }
    invoke.resolve(JSObject().apply { put("connected", false) })
  }
}
