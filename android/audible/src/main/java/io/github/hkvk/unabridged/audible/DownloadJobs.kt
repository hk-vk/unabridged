package io.github.hkvk.unabridged.audible

import android.app.job.JobInfo
import android.app.job.JobScheduler
import android.content.ComponentName
import android.content.Context
import android.os.Build
import android.os.PersistableBundle
import androidx.annotation.RequiresApi

internal const val ASIN = "asin"
internal const val TITLE = "title"

/** Each try waits this much longer than the last. */
private const val TRY_AGAIN_MS = 30_000L

/** Asks Android to run downloads, one job for each book. */
internal class DownloadJobs(private val context: Context) {
    private val scheduler = context.getSystemService(JobScheduler::class.java)

    fun isScheduled(asin: String) = scheduler.getPendingJob(idOf(asin)) != null

    fun cancel(asin: String) = scheduler.cancel(idOf(asin))

    /**
     * From Android 14 on, a transfer the person asked for runs until it is done.
     * Before that, or when Android won't have it, an ordinary job is stopped
     * every ten minutes and goes on where it was.
     */
    fun schedule(book: AudibleBook, quality: SoundQuality, wifiOnly: Boolean): Boolean = try {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE &&
            scheduler.schedule(transfer(book, quality, wifiOnly)) == JobScheduler.RESULT_SUCCESS ||
            scheduler.schedule(job(book, wifiOnly).build()) == JobScheduler.RESULT_SUCCESS
    } catch (_: IllegalStateException) {
        // An app can have about a hundred jobs waiting, and a whole library may be asked for.
        false
    }

    /** Only this kind says how large it is: Android never starts an ordinary job it thinks can't finish in ten minutes. */
    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private fun transfer(book: AudibleBook, quality: SoundQuality, wifiOnly: Boolean): JobInfo =
        job(book, wifiOnly).setUserInitiated(true).setEstimatedNetworkBytes(book.lengthMs * quality.bytesPerMs, 0).build()

    private fun job(book: AudibleBook, wifiOnly: Boolean): JobInfo.Builder {
        val about = PersistableBundle().apply {
            putString(ASIN, book.asin)
            putString(TITLE, book.title)
        }
        return JobInfo.Builder(idOf(book.asin), ComponentName(context, DownloadJob::class.java))
            .setExtras(about)
            .setRequiredNetworkType(if (wifiOnly) JobInfo.NETWORK_TYPE_UNMETERED else JobInfo.NETWORK_TYPE_ANY)
            .setBackoffCriteria(TRY_AGAIN_MS, JobInfo.BACKOFF_POLICY_LINEAR)
    }
}

/** The number Android knows a book's job and its notification by. */
internal fun idOf(asin: String) = asin.hashCode()
