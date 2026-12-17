package com.asr.asrsleep

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.widget.RemoteViews
import android.widget.Toast
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

class SleepWidgetProvider : AppWidgetProvider() {

    companion object {
        const val ACTION_SLEEP = "com.asr.asrsleep.ACTION_SLEEP"

        // Ячейка 1×1 уже ~110dp: там показываем только иконку, шире (2×1) — иконку и подпись.
        private const val COMPACT_MAX_WIDTH_DP = 110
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
        // Нажатие не открывает приложение — только отправляет команду сна.
        views.setOnClickPendingIntent(R.id.widget_sleep_root, pendingIntent)
        manager.updateAppWidget(appWidgetId, views)
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        if (intent.action != ACTION_SLEEP) return

        val pendingResult = goAsync()
        val appContext = context.applicationContext
        Thread {
            val message = try {
                sendSleepCommand(appContext)
            } catch (e: Exception) {
                "ПК недоступен"
            }
            Handler(Looper.getMainLooper()).post {
                Toast.makeText(appContext, message, Toast.LENGTH_SHORT).show()
                pendingResult.finish()
            }
        }.start()
    }

    private fun sendSleepCommand(context: Context): String {
        val notConfigured = "Задайте IP в AsrSleep"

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
                200 -> "Ноутбук уходит в сон"
                403 -> "Неверный токен"
                else -> "ПК недоступен"
            }
        } catch (e: Exception) {
            "ПК недоступен"
        } finally {
            conn.disconnect()
        }
    }
}
