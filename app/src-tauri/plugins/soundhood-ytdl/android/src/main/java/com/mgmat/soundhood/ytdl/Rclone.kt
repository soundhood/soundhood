package com.mgmat.soundhood.ytdl

import android.content.Context
import android.os.SystemClock
import android.util.Log
import java.io.File
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

/**
 * rclone (bundled as jniLibs/arm64-v8a/librclone.so, a static Go executable) driven for two things: the
 * Proton Drive login, and looking at what is on Proton Drive ([look]; only lists, see [LookWords]). Sync
 * itself is being rebuilt. All traffic goes through the in-app relay (HTTP_PROXY),
 * for the same reason yt-dlp does. The config lives in the app's private files dir; after the first
 * login only the username and rclone's cached session tokens remain in it; the password is never
 * written to disk (it is passed to that one login run through the environment).
 */
object Rclone {
  private const val TAG = "SoundhoodYtdl"
  const val REMOTE = "proton"

  class Result(val exitCode: Int, val output: String, val timedOut: Boolean)

  fun binary(ctx: Context): File = File(ctx.applicationInfo.nativeLibraryDir, "librclone.so")
  fun configFile(ctx: Context): File = File(ctx.filesDir, "rclone.conf")
  fun isBundled(ctx: Context): Boolean = binary(ctx).exists()
  /** A login Proton refused leaves the name of the token in the file, and nothing behind it. */
  fun isConnected(ctx: Context): Boolean = configFile(ctx).exists() &&
    configFile(ctx).readLines().any { it.trim().startsWith("client_access_token") && it.substringAfter('=', "").isNotBlank() }
  fun username(ctx: Context): String? {
    val f = configFile(ctx)
    if (!f.exists()) return null
    return f.readLines().firstOrNull { it.trim().startsWith("username") }?.substringAfter('=')?.trim()
  }

  fun writeBaseConfig(ctx: Context, username: String) {
    val f = configFile(ctx)
    f.parentFile?.mkdirs()
    f.writeText("[$REMOTE]\ntype = protondrive\nusername = $username\nenable_caching = false\n")
  }

  fun forget(ctx: Context) {
    configFile(ctx).delete()
    File(ctx.filesDir, "rclone-cache").deleteRecursively()
  }

  /** Proton's tokens work once: two rclone at the same time can lose the saved login. */
  private val busy = AtomicBoolean(false)
  const val TAKEN = "Proton Drive is in use already. Try again when that has ended."

  /** Takes the only place there is; false when another rclone has it. Whoever took it calls [release]. */
  fun take(): Boolean = busy.compareAndSet(false, true)
  fun release() = busy.set(false)

  private fun process(ctx: Context, args: List<String>): ProcessBuilder {
    val cmd = ArrayList<String>()
    cmd.add(binary(ctx).absolutePath)
    cmd.addAll(args)
    val pb = ProcessBuilder(cmd)
    val env = pb.environment()
    val proxy = "http://127.0.0.1:" + LocalProxy.start()
    env["HTTP_PROXY"] = proxy
    env["HTTPS_PROXY"] = proxy
    env["NO_PROXY"] = "127.0.0.1,localhost"
    env["RCLONE_CONFIG"] = configFile(ctx).absolutePath
    env["RCLONE_CACHE_DIR"] = File(ctx.filesDir, "rclone-cache").absolutePath
    // Root certificates: a plain Linux build of rclone doesn't know Android's certificate store.
    // Use the CA bundle shipped with the yt-dlp kit's python, or Android's own PEM directory.
    val pyCerts = File(File(ctx.noBackupFilesDir, "youtubedl-android"), "packages/python/usr/etc/tls/cert.pem")
    if (pyCerts.exists()) env["SSL_CERT_FILE"] = pyCerts.absolutePath
    env["SSL_CERT_DIR"] = "/system/etc/security/cacerts"
    env["HOME"] = ctx.filesDir.absolutePath
    env["TMPDIR"] = ctx.cacheDir.absolutePath
    return pb
  }

  /** How a [look] ended: what [LookWatch] says, or "taken", "engine", "login" or "offline" when it could not start. */
  class Look(val end: String, val exitCode: Int = 0, val millis: Long = 0, val list: File? = null, val log: File? = null)

  /** The run Cancel was pressed for, even before its rclone has started. */
  @Volatile private var stoppedRun = -1L
  fun stopLook(run: Long) {
    stoppedRun = run
  }

  /**
   * One list of Proton Drive, for the check with the number `run`. The list goes to one file and rclone's log to
   * another, in the app's private cache: neither into memory nor into logcat, because both hold names. Not started
   * while Proton cannot be reached ([Reach]). Ended by [stopLook], or when no byte passed the relay for ten
   * minutes; first politely, so that rclone can finish writing its login tokens, then by force.
   */
  fun look(ctx: Context, run: Long, words: List<String>): Look {
    require(LookWords.allowed(words)) { "Refused: not a list of the music folder" }
    if (!isBundled(ctx)) return Look("engine")
    if (!take()) return Look("taken")
    var running: Process? = null
    try {
      if (!isConnected(ctx)) return Look("login")
      val dir = File(ctx.cacheDir, "proton-check")
      dir.deleteRecursively()
      dir.mkdirs()
      val list = File(dir, "list.json")
      val log = File(dir, "log.jsonl")
      val reached = stoppedRun != run && Reach.proton(LocalProxy.start()) { stoppedRun == run }
      if (stoppedRun == run) return Look("stopped")
      if (!reached) return Look("offline")
      val from = SystemClock.uptimeMillis()
      val proc = try {
        process(ctx, words).redirectOutput(list).redirectError(log).start()
      } catch (e: java.io.IOException) {
        Log.e(TAG, "rclone did not start", e)
        return Look("engine")
      }
      running = proc
      // It has nothing to ask.
      try { proc.outputStream.close() } catch (_: Throwable) { }
      val watch = LookWatch()
      while (!proc.waitFor(500, TimeUnit.MILLISECONDS)) {
        when (watch.step(SystemClock.uptimeMillis(), LocalProxy.bytes.get(), stoppedRun == run)) {
          LookWatch.Act.WAIT -> {}
          LookWatch.Act.STOP -> proc.destroy()
          LookWatch.Act.FORCE -> proc.destroyForcibly()
        }
      }
      return Look(watch.end, proc.exitValue(), SystemClock.uptimeMillis() - from, list, log)
    } finally {
      // Never a free place with rclone still running.
      running?.destroyForcibly()
      release()
    }
  }

  /**
   * Runs rclone with the given arguments; every output line goes to onLine (and logcat, unless
   * logOutput is false). stdin, when given, is written to the process followed by a newline.
   */
  fun run(
    ctx: Context,
    args: List<String>,
    extraEnv: Map<String, String> = emptyMap(),
    timeoutSec: Long = 3600,
    stdin: String? = null,
    logOutput: Boolean = true,
    onLine: ((String) -> Unit)? = null
  ): Result {
    val bin = binary(ctx)
    if (!bin.exists()) return Result(127, "rclone is not bundled in this build (librclone.so missing)", false)
    val pb = process(ctx, args)
    pb.redirectErrorStream(true)
    pb.environment().putAll(extraEnv)
    val proc = pb.start()
    if (stdin != null) {
      try {
        proc.outputStream.bufferedWriter().use { it.write(stdin); it.write("\n") }
      } catch (_: Throwable) {
        proc.destroyForcibly()
        return Result(1, "could not pass input to rclone", false)
      }
    }
    val out = StringBuilder()
    val reader = thread(isDaemon = true) {
      try {
        proc.inputStream.bufferedReader().forEachLine { line ->
          if (out.length < 200_000) out.append(line).append('\n')
          if (logOutput) Log.i(TAG, "rclone: $line")
          onLine?.invoke(line)
        }
      } catch (_: Throwable) {
      }
    }
    val finished = proc.waitFor(timeoutSec, TimeUnit.SECONDS)
    if (!finished) {
      proc.destroyForcibly()
      reader.join(2000)
      return Result(124, out.toString() + "\n(rclone stopped: took longer than ${timeoutSec}s)", true)
    }
    reader.join(5000)
    return Result(proc.exitValue(), out.toString(), false)
  }

  /**
   * `rclone obscure -`: the reversible encoding rclone expects for password values. The secret goes
   * in on stdin, never in argv (readable in /proc while rclone runs), and the result is never
   * logged: obscured is reversible, so it is as good as the password.
   */
  fun obscure(ctx: Context, secret: String): String? {
    val r = run(ctx, listOf("obscure", "-"), timeoutSec = 30, stdin = secret, logOutput = false)
    if (r.exitCode != 0) return null
    return r.output.trim().lines().lastOrNull()?.trim()
  }
}
