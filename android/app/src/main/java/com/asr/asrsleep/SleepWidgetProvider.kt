package com.asr.asrsleep

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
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
    }

    override fun onUpdate(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetIds: IntArray
    ) {
        for (appWidgetId in appWidgetIds) {
            val views = RemoteViews(context.packageName, R.layout.widget_sleep)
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
            appWidgetManager.updateAppWidget(appWidgetId, views)
        }
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        if (intent.action == ACTION_SLEEP) {
            val pendingResult = goAsync()
            Thread {
                val message = try {
                    sendSleepCommand(context)
                } catch (_: Exception) {
                    "ПК недоступен"
                } finally {
                    pendingResult.finish()
                }
                Handler(Looper.getMainLooper()).post {
                    Toast.makeText(context.applicationContext, message, Toast.LENGTH_SHORT).show()
                }
            }.start()
        }
    }

    private fun sendSleepCommand(context: Context): String {
        val configFile = File(context.filesDir, "config.json")
        if (!configFile.exists()) {
            return "Задайте IP в AsrSleep"
        }

        val json = JSONObject(configFile.readText())
        val ip = json.optString("ip", "").trim()
        val port = json.optInt("port", 8765)
        val token = json.optString("token", "").trim()

        if (ip.isEmpty()) {
            return "Задайте IP в AsrSleep"
        }

        val url = URL("http://$ip:$port/sleep")
        val conn = (url.openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            connectTimeout = 3000
            readTimeout = 3000
            setRequestProperty("X-Token", token)
            doOutput = false
        }

        return try {
            when (conn.responseCode) {
                200 -> "Ноутбук уходит в сон"
                403 -> "Неверный токен"
                else -> "ПК недоступен"
            }
        } catch (_: Exception) {
            "ПК недоступен"
        } finally {
            conn.disconnect()
        }
    }
}
