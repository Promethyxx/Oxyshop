package io.github.promethyxx.oxyshop

import android.app.job.JobParameters
import android.app.job.JobService
import android.content.Context

class NotifyJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        run(this, params.jobId)
        return false
    }

    override fun onStopJob(params: JobParameters): Boolean = false

    private companion object {
        init {
            System.loadLibrary("oxyshop_and")
        }

        @JvmStatic
        external fun run(context: Context, jobId: Int)
    }
}
