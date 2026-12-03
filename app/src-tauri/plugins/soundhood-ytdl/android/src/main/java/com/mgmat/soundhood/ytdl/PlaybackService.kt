package com.mgmat.soundhood.ytdl

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.util.Log
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import java.util.concurrent.Executors

/** What the player does, as the web page tells it. Times in milliseconds; 0 = unknown. */
data class NowPlaying(
  val state: State,
  val title: String = "",
  val artist: String = "",
  val album: String = "",
  val path: String = "",
  val durationMs: Long = 0,
  val positionMs: Long = 0,
) {
  enum class State { NONE, LOADING, PLAYING, PAUSED }
}

/**
 * The phone's side of playback. The web page plays the music; this foreground service tells Android
 * that it does, which brings two things:
 *
 * - the next song may start while the phone is locked. Without a media service, Android 15 and later
 *   refuse an app in the background the audio focus it needs to start a song ("AudioHardening focus
 *   request ignored"), and the process may be frozen as soon as a song ends;
 * - Android's own media controls (lock screen, notification shade, headphones, car): a MediaSession
 *   with the song, its cover and its position. A button pressed there is handed to the page
 *   ([onAsk]), which does it and tells the new state back. Nothing is decided here.
 *
 * The service starts with the first song, while the app is on screen, and stays through the gap
 * between songs and for a while after a pause: once gone it could not be started again from the
 * background.
 *
 * Interim: the Phase 3 player plugin (Media3) replaces it.
 */
class PlaybackService : Service() {
  private val main = Handler(Looper.getMainLooper())
  private val idle = Runnable { end() }
  private val artWorker = Executors.newSingleThreadExecutor()
  private var wake: PowerManager.WakeLock? = null
  private lateinit var session: MediaSession
  private var inForeground = false

  /** What the controls show now; null until the first song. */
  private var shown: NowPlaying? = null
  @Volatile private var artPath = ""
  private var art: Bitmap? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    instance = this
    wake = (getSystemService(Context.POWER_SERVICE) as PowerManager)
      .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "soundhood:playback")
      .apply { setReferenceCounted(false) }
    session = MediaSession(this, "Soundhood").apply {
      @Suppress("DEPRECATION") // implied since Android 8, needed before
      setFlags(MediaSession.FLAG_HANDLES_MEDIA_BUTTONS or MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS)
      setPlaybackToLocal(
        AudioAttributes.Builder()
          .setUsage(AudioAttributes.USAGE_MEDIA)
          .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
          .build(),
      )
      setSessionActivity(openApp())
      setCallback(
        object : MediaSession.Callback() {
          override fun onPlay() = ask(PLAY)
          override fun onPause() = ask(PAUSE)
          override fun onStop() = ask(PAUSE)
          override fun onSkipToNext() = ask(NEXT)
          override fun onSkipToPrevious() = ask(PREVIOUS)
          override fun onSeekTo(pos: Long) = ask(SEEK, pos)
        },
        main,
      )
      isActive = true
    }
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      // A button of the notification (before Android 13; from 13 on the session's own are shown).
      ASK -> {
        intent.getStringExtra(WHAT)?.let { ask(it) }
        if (shown == null) stopSelf(startId)
      }
      // Swiped away. Music that plays keeps its controls.
      DISMISSED ->
        if (shown == null) stopSelf(startId)
        else if (latest.state != NowPlaying.State.PLAYING) end()
      // The start: from here Android wants the notification within seconds, whatever came since.
      else -> {
        goForeground(latest)
        follow(latest)
      }
    }
    return START_NOT_STICKY
  }

  private fun follow(now: NowPlaying) {
    when (now.state) {
      NowPlaying.State.NONE -> end()
      NowPlaying.State.PLAYING -> {
        main.removeCallbacks(idle)
        publish(now)
        // Timed, so it can never be left on. While sound is playing Android keeps the phone awake itself.
        wake?.acquire(AWAKE_PLAYING_MS)
      }
      // The song ended or was paused: awake long enough to load the next one, here for a later play.
      NowPlaying.State.LOADING, NowPlaying.State.PAUSED -> {
        val before = shown?.state
        publish(now)
        if (before != now.state) {
          wake?.acquire(AWAKE_BETWEEN_MS)
          main.removeCallbacks(idle)
          main.postDelayed(idle, STAY_AFTER_PAUSE_MS)
        }
      }
    }
  }

  /** The session and, where it shows something else than before, the notification. */
  private fun publish(now: NowPlaying) {
    val before = shown
    shown = now
    val newSong = before == null || before.path != now.path
    if (newSong) loadArt(now.path)
    val playing = now.state == NowPlaying.State.PLAYING
    session.setPlaybackState(
      PlaybackState.Builder()
        .setActions(ACTIONS or if (now.durationMs > 0) PlaybackState.ACTION_SEEK_TO else 0)
        .setState(
          when (now.state) {
            NowPlaying.State.PLAYING -> PlaybackState.STATE_PLAYING
            NowPlaying.State.LOADING -> PlaybackState.STATE_BUFFERING
            else -> PlaybackState.STATE_PAUSED
          },
          now.positionMs,
          if (playing) 1f else 0f,
        )
        .build(),
    )
    val sameText = before != null && before.title == now.title && before.artist == now.artist && before.album == now.album
    if (newSong || !sameText || before?.durationMs != now.durationMs) setMetadata(now)
    // A seek or a corrected position needs no new notification.
    if (newSong || !sameText || before?.state != now.state) goForeground(now)
  }

  private fun setMetadata(now: NowPlaying) {
    session.setMetadata(
      MediaMetadata.Builder()
        .putString(MediaMetadata.METADATA_KEY_TITLE, now.title.ifEmpty { "Soundhood" })
        .putString(MediaMetadata.METADATA_KEY_ARTIST, now.artist)
        .putString(MediaMetadata.METADATA_KEY_ALBUM, now.album)
        .apply {
          if (now.durationMs > 0) putLong(MediaMetadata.METADATA_KEY_DURATION, now.durationMs)
          art?.let { putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it) }
        }
        .build(),
    )
  }

  /** The cover inside the song's file, read off the main thread; shown if the song is still on. */
  private fun loadArt(path: String) {
    artPath = path
    art = null
    if (path.isEmpty()) return
    artWorker.execute {
      if (artPath != path) return@execute // skipped meanwhile
      val picture = CoverArt.read(path) ?: return@execute
      main.post {
        val now = shown ?: return@post
        if (instance !== this || artPath != path) return@post
        art = picture
        setMetadata(now)
        goForeground(now)
      }
    }
  }

  private fun goForeground(now: NowPlaying) {
    if (!toForeground(now)) stopSelf()
  }

  /** False when Android does not allow it now. */
  private fun toForeground(now: NowPlaying): Boolean {
    val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK else 0
    try {
      ServiceCompat.startForeground(this, NOTIFICATION_ID, notification(now), type)
      inForeground = true
      return true
    } catch (e: Exception) {
      Log.e(TAG, "not allowed to run in the foreground", e)
      return false
    }
  }

  private fun notification(now: NowPlaying): Notification {
    val playing = now.state == NowPlaying.State.PLAYING
    val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager)
        .createNotificationChannel(NotificationChannel(CHANNEL, "Playing music", NotificationManager.IMPORTANCE_LOW))
      Notification.Builder(this, CHANNEL)
    } else {
      @Suppress("DEPRECATION")
      Notification.Builder(this).setPriority(Notification.PRIORITY_LOW)
    }
    return builder
      .setSmallIcon(R.drawable.ic_soundhood_playing)
      .setLargeIcon(art)
      .setContentTitle(now.title.ifEmpty { "Soundhood" })
      .setContentText(now.artist)
      .setContentIntent(openApp())
      .setDeleteIntent(command(DISMISSED, DISMISSED_CODE))
      .setCategory(Notification.CATEGORY_TRANSPORT)
      .setVisibility(Notification.VISIBILITY_PUBLIC)
      .setOngoing(playing)
      .setOnlyAlertOnce(true)
      .setShowWhen(false)
      .addAction(button(android.R.drawable.ic_media_previous, "Previous", PREVIOUS, 1))
      .addAction(
        if (playing) button(android.R.drawable.ic_media_pause, "Pause", PAUSE, 2)
        else button(android.R.drawable.ic_media_play, "Play", PLAY, 3),
      )
      .addAction(button(android.R.drawable.ic_media_next, "Next", NEXT, 4))
      // The session makes it a media notification: Android shows those as its media controls, also
      // without the notification permission (which Soundhood does not ask for).
      .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0, 1, 2))
      .build()
  }

  private fun button(icon: Int, label: String, what: String, code: Int): Notification.Action =
    Notification.Action.Builder(Icon.createWithResource(this, icon), label, command(ASK, code, what)).build()

  private fun command(action: String, code: Int, what: String? = null): PendingIntent =
    PendingIntent.getService(
      this,
      code,
      Intent(this, PlaybackService::class.java).setAction(action).apply { if (what != null) putExtra(WHAT, what) },
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

  private fun openApp(): PendingIntent? =
    packageManager.getLaunchIntentForPackage(packageName)?.let {
      PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

  /** Hands a press to the page. The phone may be about to sleep: awake long enough for it to act. */
  private fun ask(what: String, positionMs: Long? = null) {
    wake?.let { if (!it.isHeld) it.acquire(AWAKE_BETWEEN_MS) }
    // Android 16 counts a session paused for 10 minutes as left and may take the service out of the foreground. A press
    // on its controls allows it back for some seconds; the page needs it there before it starts the song (audio focus).
    if (what != PAUSE) shown?.let { toForeground(it) }
    onAsk?.invoke(what, positionMs)
  }

  private fun end() {
    // Android ends the app when a service started for the foreground stops before it got there.
    if (!inForeground) goForeground(latest)
    stopSelf()
  }

  /** Swiped away from Recents: the page that plays the music goes with the app's screen. */
  override fun onTaskRemoved(rootIntent: Intent?) {
    end()
    super.onTaskRemoved(rootIntent)
  }

  override fun onDestroy() {
    main.removeCallbacks(idle)
    artWorker.shutdown()
    session.isActive = false
    session.release()
    wake?.let { if (it.isHeld) it.release() }
    if (instance === this) instance = null
    super.onDestroy()
  }

  companion object {
    private const val TAG = "SoundhoodPlayback"
    private const val CHANNEL = "playback"
    private const val NOTIFICATION_ID = 41
    private const val ASK = "com.mgmat.soundhood.playback.ASK"
    private const val DISMISSED = "com.mgmat.soundhood.playback.DISMISSED"
    private const val DISMISSED_CODE = 5
    private const val WHAT = "what"
    private const val AWAKE_PLAYING_MS = 15 * 60 * 1000L
    private const val AWAKE_BETWEEN_MS = 30 * 1000L
    /** The clock stands still while the phone sleeps: at least this long. */
    private const val STAY_AFTER_PAUSE_MS = 2 * 60 * 60 * 1000L

    // What a press asks for (app/src/features/player/mediaActions.ts has the same words).
    private const val PLAY = "play"
    private const val PAUSE = "pause"
    private const val NEXT = "next"
    private const val PREVIOUS = "previous"
    private const val SEEK = "seek"

    private const val ACTIONS = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or
      PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_SKIP_TO_NEXT or
      PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_STOP

    // All of it is touched on the main thread only.

    /** The running service. */
    private var instance: PlaybackService? = null

    /** The last thing the page told, also while the service is still starting. */
    private var latest = NowPlaying(NowPlaying.State.NONE)

    /** A press on Android's controls: what, and where to for a seek. The plugin hands it to the page. */
    var onAsk: ((what: String, positionMs: Long?) -> Unit)? = null

    /** Main thread. Starts the service with the first song, then keeps it told. */
    fun update(ctx: Context, now: NowPlaying) {
      latest = now
      val running = instance
      if (running != null) {
        running.follow(now)
        return
      }
      if (now.state != NowPlaying.State.PLAYING) return
      try {
        ContextCompat.startForegroundService(ctx, Intent(ctx, PlaybackService::class.java))
      } catch (e: Exception) {
        // Asked from the background (Android 12 and later): the music plays, only the next song may wait.
        Log.w(TAG, "not started", e)
      }
    }
  }
}
