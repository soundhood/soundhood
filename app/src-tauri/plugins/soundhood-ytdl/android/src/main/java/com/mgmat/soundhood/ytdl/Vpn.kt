package com.mgmat.soundhood.ytdl

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities

/**
 * Whether this app's traffic goes through a VPN now. Asked only after YouTube refused a download and while the app
 * waits for it. Which VPN it is, is never asked. A VPN that leaves Soundhood out counts as off: then its traffic
 * does not go through it.
 */
object Vpn {
  fun state(ctx: Context): String {
    return try {
      val net = ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
      val caps = net?.activeNetwork?.let { net.getNetworkCapabilities(it) }
      when {
        caps == null -> "unknown" // offline
        caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) -> "on"
        else -> "off"
      }
    } catch (_: RuntimeException) {
      "unknown"
    }
  }
}
