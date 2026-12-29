package thing.revived;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import java.io.IOException;

/** Android starts this now and then, also when the app isn't open, to look for a new version and to put it in. */
public final class Updater extends JobService {
    static final int LOOK = 1, WAIT = 2;
    private static final long EVERY = 6 * 3600_000L, AGAIN = 15 * 60_000L;

    /** Sees to it that it runs, or doesn't, by the switch. */
    static void plan(Hub h) {
        JobScheduler j = h.getSystemService(JobScheduler.class);
        if (!h.flag(Update.ALONE, true)) { j.cancel(LOOK); j.cancel(WAIT); return; }
        if (j.getPendingJob(LOOK) == null) j.schedule(job(h, LOOK).setPeriodic(EVERY).build());
    }
    /** For a version that is there and waits for its moment. */
    static void later(Hub h, long ms) { h.getSystemService(JobScheduler.class).schedule(job(h, WAIT).setMinimumLatency(ms).setBackoffCriteria(AGAIN, JobInfo.BACKOFF_POLICY_LINEAR).build()); }
    private static JobInfo.Builder job(Context c, int id) { return new JobInfo.Builder(id, new ComponentName(c, Updater.class)).setPersisted(true).setRequiredNetworkType(JobInfo.NETWORK_TYPE_NOT_ROAMING).setRequiresBatteryNotLow(true); }

    @Override public boolean onStartJob(JobParameters p) {
        Hub h = Hub.of(this);
        boolean first = p.getJobId() == LOOK;
        new Thread(() -> {
            boolean waits = false;
            try { waits = Update.step(h, first); } catch (IOException | RuntimeException e) { h.diary.add("update: " + e.getClass().getSimpleName()); }
            if (waits && first) later(h, AGAIN);
            jobFinished(p, waits && !first);
        }, "update").start();
        return true;
    }
    @Override public boolean onStopJob(JobParameters p) { return p.getJobId() == WAIT; }
}
