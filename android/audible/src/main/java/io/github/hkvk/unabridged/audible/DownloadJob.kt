package io.github.hkvk.unabridged.audible

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationManager
import android.app.job.JobParameters
import android.app.job.JobService
import android.os.Build
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.launch

private const val NOTICE_EVERY_MS = 1_000L

/** Runs downloads while Android lets it, with a notification for each. */
@SuppressLint("SpecifyJobSchedulerIdRange")
internal class DownloadJob : JobService() {
    private val scope = MainScope()
    private val running = HashMap<Int, Job>()

    override fun onStartJob(params: JobParameters): Boolean {
        val asin = params.extras.getString(ASIN) ?: return false
        val notice = DownloadNotice(this, asin, params.extras.getString(TITLE).orEmpty())
        show(params, notice.of(Download.Waiting(0f)))
        val audible = Audible.get(this)
        running[params.jobId] = scope.launch {
            val telling = launch {
                audible.downloads.all.mapNotNull { it[asin] }.conflate().collect {
                    show(params, notice.of(it))
                    delay(NOTICE_EVERY_MS)
                }
            }
            audible.account.first { it != Account.Loading }
            val again = audible.downloads.run(asin)
            telling.cancel()
            end(params)
            jobFinished(params, again)
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        end(params)
        val byListener = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
            params.stopReason == JobParameters.STOP_REASON_USER
        val asin = params.extras.getString(ASIN) ?: return false
        return Audible.get(this).downloads.stopped(asin, byListener)
    }

    override fun onDestroy() {
        running.values.forEach(Job::cancel)
    }

    private fun show(params: JobParameters, notice: Notification) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            setNotification(params, params.jobId, notice, JOB_END_NOTIFICATION_POLICY_REMOVE)
        } else {
            getSystemService(NotificationManager::class.java).notify(params.jobId, notice)
        }
    }

    private fun end(params: JobParameters) {
        running.remove(params.jobId)?.cancel()
        getSystemService(NotificationManager::class.java).cancel(params.jobId)
    }
}
