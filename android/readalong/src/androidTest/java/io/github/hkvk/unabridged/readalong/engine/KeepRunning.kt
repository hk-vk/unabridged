package io.github.hkvk.unabridged.readalong.engine

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** Keeps the test going with the screen off. Android freezes a process that has neither a screen nor one of these. */
class KeepRunning : Service() {
    private val awake by lazy {
        getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "readalong:test")
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel(CHANNEL, "Tests", NotificationManager.IMPORTANCE_LOW))
        val notification = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_popup_sync)
            .setContentTitle("Measuring read along")
            .build()
        ServiceCompat.startForeground(this, 1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        awake.acquire(TimeUnit.MINUTES.toMillis(30))
        started.countDown()
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        if (awake.isHeld) awake.release()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        private const val CHANNEL = "tests"
        private val started = CountDownLatch(1)

        inline fun <T> during(context: Context, work: () -> T): T {
            start(context)
            try {
                return work()
            } finally {
                context.stopService(Intent(context, KeepRunning::class.java))
            }
        }

        fun start(context: Context) {
            ContextCompat.startForegroundService(context, Intent(context, KeepRunning::class.java))
            check(started.await(10, TimeUnit.SECONDS)) { "The foreground service didn't start" }
        }
    }
}
