package app.planner.desktop

import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import org.json.JSONObject

/** Shows what is due, and has Android wake the app for the next one. */
object Alerts {
  private const val CHANNEL = "alerts"
  /** If a look failed, or gave nothing. */
  private const val LATER = 15 * 60_000L
  private val thread = Executors.newSingleThreadExecutor()

  fun soon(context: Context, sync: Boolean = false, done: () -> Unit = {}) {
    val app = context.applicationContext
    thread.execute {
      look(app, sync)
      done()
    }
  }

  fun look(context: Context, sync: Boolean) {
    var next = System.currentTimeMillis() + LATER
    try {
      val told = Native.look(context, sync)
      if (told.isNotEmpty()) {
        val found = JSONObject(told)
        next = found.getLong("next")
        val show = found.getJSONArray("show")
        for (i in 0 until show.length()) {
          show.getJSONArray(i).let { show(context, it.getString(0), it.getString(1)) }
        }
      }
    } catch (e: Exception) {
      // Without the message, which could hold what was saved.
      Log.e("Planner", "look: ${e.javaClass.simpleName}")
    }
    wake(context, next)
  }

  private fun wake(context: Context, at: Long) {
    val alarms = context.getSystemService(AlarmManager::class.java)
    val intent = Intent(context, Woken::class.java)
    val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    val wake = PendingIntent.getBroadcast(context, 0, intent, flags)
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarms.canScheduleExactAlarms()) {
      alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, wake)
    } else {
      alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, wake)
    }
  }

  /** Not without the permission, nor if they are off in Android's settings. */
  fun allowed(context: Context): Boolean {
    val manager = context.getSystemService(NotificationManager::class.java)
    return manager.areNotificationsEnabled() &&
      manager.getNotificationChannel(CHANNEL)?.importance != NotificationManager.IMPORTANCE_NONE
  }

  private fun show(context: Context, title: String, text: String) {
    val manager = context.getSystemService(NotificationManager::class.java)
    manager.createNotificationChannel(NotificationChannel(CHANNEL, "Alerts", NotificationManager.IMPORTANCE_HIGH))
    val open =
      PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
    val one =
      NotificationCompat.Builder(context, CHANNEL)
        .setSmallIcon(R.drawable.ic_alert)
        .setContentTitle(title)
        .setContentText(text)
        .setStyle(NotificationCompat.BigTextStyle().bigText(text))
        .setContentIntent(open)
        .setAutoCancel(true)
        .build()
    // Two courses may have an "Assignment 4" at the same time.
    manager.notify("$title|$text", 0, one)
  }

  /** The other devices' changes, a few times an hour. */
  fun follow(context: Context) {
    val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
    val work = PeriodicWorkRequestBuilder<Follow>(15, TimeUnit.MINUTES).setConstraints(online).build()
    WorkManager.getInstance(context).enqueueUniquePeriodicWork("follow", ExistingPeriodicWorkPolicy.KEEP, work)
  }
}

/** Its time has come, the phone has started, the app is new, or the clock was set. */
class Woken : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val pending = goAsync()
    Alerts.soon(context) { pending.finish() }
  }
}

class Follow(context: Context, params: WorkerParameters) : Worker(context, params) {
  override fun doWork(): Result {
    Alerts.look(applicationContext, true)
    return Result.success()
  }
}
