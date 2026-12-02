package com.mgmat.soundhood.ytdl

import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory
import kotlin.concurrent.thread

/**
 * Whether Proton can be reached right now, asked before rclone is started: rclone can take a failed start for a
 * refused login and empty the saved one (its fault #8135), a lost connection included. The same way through the
 * relay as rclone's, and Proton's certificate is checked, so a Wi-Fi login page does not pass for Proton. The
 * connection is closed again; nothing is asked and nothing about the user is sent.
 *
 * It makes a lost login unlikely, not impossible: the connection can still drop after this.
 *
 * Pure, like [LookWatch]: no Android in it.
 */
object Reach {
  /** Where the rclone in the app (1.75.1) talks to Proton. */
  const val HOST = "drive-api.proton.me"
  private const val PORT = 443
  private const val LIMIT_MS = 20_000L

  /** Blocks until the answer is there, for 20 s at most; `stopped` (Cancel) ends the wait at once. */
  fun proton(relayPort: Int, stopped: () -> Boolean): Boolean {
    val reached = AtomicBoolean(false)
    val socket = Socket()
    val asking = thread(name = "proton-reach", isDaemon = true) {
      try {
        connect(socket, relayPort)
        reached.set(true)
      } catch (_: Exception) {
      }
    }
    val from = System.nanoTime()
    while (asking.isAlive && !stopped() && System.nanoTime() - from < TimeUnit.MILLISECONDS.toNanos(LIMIT_MS)) {
      asking.join(100)
    }
    // Also ends a try that still waits.
    try { socket.close() } catch (_: IOException) { }
    return reached.get()
  }

  private fun connect(socket: Socket, relayPort: Int) {
    socket.connect(InetSocketAddress(InetAddress.getByAddress("localhost", byteArrayOf(127, 0, 0, 1)), relayPort), 5_000)
    socket.getOutputStream().run {
      write("CONNECT $HOST:$PORT HTTP/1.1\r\nHost: $HOST:$PORT\r\n\r\n".toByteArray())
      flush()
    }
    if (!answer(socket).startsWith("HTTP/1.1 200")) throw IOException("the relay did not reach Proton")
    val tls = (SSLSocketFactory.getDefault() as SSLSocketFactory).createSocket(socket, HOST, PORT, true) as SSLSocket
    // Without this only the certificate is checked, and not whose it is.
    tls.sslParameters = tls.sslParameters.apply { endpointIdentificationAlgorithm = "HTTPS" }
    tls.startHandshake()
  }

  /** The head of the relay's answer, and not one byte of what follows it. */
  private fun answer(socket: Socket): String {
    val head = StringBuilder()
    while (!head.endsWith("\r\n\r\n")) {
      val b = socket.getInputStream().read()
      if (b < 0 || head.length > 4096) throw IOException("the relay hung up")
      head.append(b.toChar())
    }
    return head.toString()
  }
}
