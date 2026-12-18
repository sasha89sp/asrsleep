package com.asr.asrsleep

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.widget.RemoteViews
import android.widget.Toast
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

class SleepWidgetProvider : AppWidgetProvider() {

    companion object {
        const val ACTION_SLEEP = "com.asr.asrsleep.ACTION_SLEEP"
        const val ACTION_LOCK = "com.asr.asrsleep.ACTION_LOCK"
        const val ACTION_VIBRATE = "com.asr.asrsleep.ACTION_VIBRATE"
        const val EXTRA_SUCCESS = "extra_success"

        // Ячейка 1×1 уже ~110dp: там показываем только иконку, шире (2×1) — иконку и подпись.
        private const val COMPACT_MAX_WIDTH_DP = 110

        @JvmStatic
        @Suppress("DEPRECATION")
        fun vibrateFeedback(context: Context, success: Boolean) {
            try {
                val vibrator = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    val vibratorManager = context.getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as? VibratorManager
                    vibratorManager?.defaultVibrator
                } else {
                    context.getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
                } ?: return

                if (!vibrator.hasVibrator()) return

                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    if (success) {
                        vibrator.vibrate(VibrationEffect.createOneShot(75, VibrationEffect.DEFAULT_AMPLITUDE))
                    } else {
                        val timings = longArrayOf(0, 75, 75, 120)
                        vibrator.vibrate(VibrationEffect.createWaveform(timings, -1))
                    }
                } else {
                    if (success) {
                        vibrator.vibrate(75)
                    } else {
                        vibrator.vibrate(longArrayOf(0, 75, 75, 120), -1)
                    }
                }
            } catch (_: Exception) {}
        }

        @JvmStatic
        fun sendSleepCommand(context: Context): Pair<String, Boolean> {
            val notConfigured = Pair("Задайте IP в AsrSleep", false)

            val configFile = File(context.filesDir, "config.json")
            if (!configFile.exists()) return notConfigured

            val json = try {
                JSONObject(configFile.readText())
            } catch (e: Exception) {
                return notConfigured
            }
            val ip = json.optString("ip", "").trim()
            val port = json.optInt("port", 8765)
            val token = json.optString("token", "").trim()
            if (ip.isEmpty()) return notConfigured

            val conn = URL("http://$ip:$port/sleep").openConnection() as HttpURLConnection
            return try {
                conn.requestMethod = "POST"
                conn.connectTimeout = 3000
                conn.readTimeout = 3000
                conn.doOutput = true
                conn.setFixedLengthStreamingMode(0)
                conn.setRequestProperty("X-Token", token)
                conn.outputStream.close()
                when (conn.responseCode) {
                    200 -> Pair("Ноутбук уходит в сон", true)
                    403 -> Pair("Неверный токен", false)
                    else -> Pair("ПК недоступен", false)
                }
            } catch (e: Exception) {
                Pair("ПК недоступен", false)
            } finally {
                conn.disconnect()
            }
        }

        @JvmStatic
        fun sendLockCommand(context: Context): Pair<String, Boolean> {
            val notConfigured = Pair("Задайте IP в AsrSleep", false)

            val configFile = File(context.filesDir, "config.json")
            if (!configFile.exists()) return notConfigured

            val json = try {
                JSONObject(configFile.readText())
            } catch (e: Exception) {
                return notConfigured
            }
            val ip = json.optString("ip", "").trim()
            val port = json.optInt("port", 8765)
            val token = json.optString("token", "").trim()
            if (ip.isEmpty()) return notConfigured

            val conn = URL("http://$ip:$port/lock").openConnection() as HttpURLConnection
            return try {
                conn.requestMethod = "POST"
                conn.connectTimeout = 3000
                conn.readTimeout = 3000
                conn.doOutput = true
                conn.setFixedLengthStreamingMode(0)
                conn.setRequestProperty("X-Token", token)
                conn.outputStream.close()
                when (conn.responseCode) {
                    200 -> Pair("Экран ПК заблокирован 🔒", true)
                    403 -> Pair("Неверный токен", false)
                    else -> Pair("ПК недоступен", false)
                }
            } catch (e: Exception) {
                Pair("ПК недоступен", false)
            } finally {
                conn.disconnect()
            }
        }
    }

    override fun onUpdate(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetIds: IntArray
    ) {
        for (id in appWidgetIds) {
            updateWidget(context, appWidgetManager, id)
        }
    }

    override fun onAppWidgetOptionsChanged(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetId: Int,
        newOptions: Bundle
    ) {
        updateWidget(context, appWidgetManager, appWidgetId)
    }

    private fun updateWidget(context: Context, manager: AppWidgetManager, appWidgetId: Int) {
        val minWidthDp = manager.getAppWidgetOptions(appWidgetId)
            .getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 0)
        val layout = if (minWidthDp in 1 until COMPACT_MAX_WIDTH_DP) {
            R.layout.widget_sleep_compact
        } else {
            R.layout.widget_sleep
        }

        val views = RemoteViews(context.packageName, layout)
        val intent = Intent(context, SleepWidgetProvider::class.java).apply {
            action = ACTION_SLEEP
        }
        val pendingIntent = PendingIntent.getBroadcast(
            context,
            0,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        views.setOnClickPendingIntent(R.id.widget_sleep_root, pendingIntent)
        manager.updateAppWidget(appWidgetId, views)
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        if (intent.action == ACTION_VIBRATE) {
            val success = intent.getBooleanExtra(EXTRA_SUCCESS, false)
            vibrateFeedback(context.applicationContext, success)
            return
        }
        if (intent.action == ACTION_LOCK) {
            val pendingResult = goAsync()
            val appContext = context.applicationContext
            Thread {
                val (message, success) = try {
                    sendLockCommand(appContext)
                } catch (e: Exception) {
                    Pair("ПК недоступен", false)
                }
                vibrateFeedback(appContext, success)
                Handler(Looper.getMainLooper()).post {
                    Toast.makeText(appContext, message, Toast.LENGTH_SHORT).show()
                    pendingResult.finish()
                }
            }.start()
            return
        }
        if (intent.action != ACTION_SLEEP) return

        val pendingResult = goAsync()
        val appContext = context.applicationContext
        Thread {
            val (message, success) = try {
                sendSleepCommand(appContext)
            } catch (e: Exception) {
                Pair("ПК недоступен", false)
            }
            vibrateFeedback(appContext, success)
            Handler(Looper.getMainLooper()).post {
                Toast.makeText(appContext, message, Toast.LENGTH_SHORT).show()
                pendingResult.finish()
            }
        }.start()
    }
}
