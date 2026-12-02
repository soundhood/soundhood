package com.mgmat.soundhood.ytdl

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/**
 * Lets the next song start while the phone is locked. The web page plays the music; this foreground
 * service only tells Android that it does. Without one, Android 15 and later refuse an app in the
 * background the audio focus it needs to start a song ("AudioHardening focus request ignored"), and
 * the process may be frozen as soon as a song ends. The service starts with the first song, while
 * the app is on screen, and stays through the gap between songs and for a while after a pause: once
 * gone it could not be started again from the background.
 *
 * Interim: the Phase 3 player plugin (Media3) replaces it.
 */
class PlaybackService : Service() {
  private val main = Handler(Looper.getMainLooper())
  private val idle = Runnable { stopSelf() }
  private var wake: PowerManager.WakeLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    instance = this
    wake = (getSystemService(Context.POWER_SERVICE) as PowerManager)
      .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "soundhood:playback")
      .apply { setReferenceCounted(false) }
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    show(intent?.getStringExtra(TITLE).orEmpty(), intent?.getStringExtra(ARTIST).orEmpty())
    return START_NOT_STICKY
  }

  /** A song plays: the notification names it, and the phone stays awake. */
  private fun show(title: String, artist: String) {
    main.removeCallbacks(idle)
    val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK else 0
    try {
      ServiceCompat.startForeground(this, NOTIFICATION_ID, notification(title, artist), type)
    } catch (e: Exception) {
      Log.e(TAG, "not allowed to run in the foreground", e)
      stopSelf()
      return
    }
    // Timed, so it can never be left on. While sound is playing Android keeps the phone awake itself.
    wake?.acquire(AWAKE_PLAYING_MS)
  }

  /** The song ended or was paused: awake long enough to load the next one, here for a later play. */
  private fun rest() {
    wake?.acquire(AWAKE_BETWEEN_MS)
    main.removeCallbacks(idle)
    main.postDelayed(idle, STAY_AFTER_PAUSE_MS)
  }

  private fun notification(title: String, artist: String): Notification {
    val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      manager.createNotificationChannel(NotificationChannel(CHANNEL, "Playing music", NotificationManager.IMPORTANCE_LOW))
    }
    val open = packageManager.getLaunchIntentForPackage(packageName)?.let {
      PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    return NotificationCompat.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.ic_soundhood_playing)
      .setContentTitle(title.ifEmpty { "Soundhood" })
      .setContentText(artist)
      .setContentIntent(open)
      .setCategory(NotificationCompat.CATEGORY_TRANSPORT)
      .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
      .setOngoing(true)
      .setSilent(true)
      .setShowWhen(false)
      .build()
  }

  /** Swiped away from Recents: the page that plays the music goes with the app's screen. */
  override fun onTaskRemoved(rootIntent: Intent?) {
    stopSelf()
    super.onTaskRemoved(rootIntent)
  }

  override fun onDestroy() {
    main.removeCallbacks(idle)
    wake?.let { if (it.isHeld) it.release() }
    if (instance === this) instance = null
    super.onDestroy()
  }

  companion object {
    private const val TAG = "SoundhoodPlayback"
    private const val CHANNEL = "playback"
    private const val NOTIFICATION_ID = 41
    private const val TITLE = "title"
    private const val ARTIST = "artist"
    private const val AWAKE_PLAYING_MS = 15 * 60 * 1000L
    private const val AWAKE_BETWEEN_MS = 30 * 1000L
    private const val STAY_AFTER_PAUSE_MS = 10 * 60 * 1000L

    /** The running service; touched on the main thread only. */
    private var instance: PlaybackService? = null

    /** Main thread. Starts the service with the first song, then keeps it told. */
    fun update(ctx: Context, playing: Boolean, title: String, artist: String) {
      val running = instance
      if (!playing) {
        running?.rest()
        return
      }
      if (running != null) {
        running.show(title, artist)
        return
      }
      val start = Intent(ctx, PlaybackService::class.java).putExtra(TITLE, title).putExtra(ARTIST, artist)
      try {
        ContextCompat.startForegroundService(ctx, start)
      } catch (e: Exception) {
        // Asked from the background (Android 12 and later): the music plays, only the next song may wait.
        Log.w(TAG, "not started", e)
      }
    }
  }
}