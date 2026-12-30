package io.recollectbeat.player

import android.app.Activity
import android.content.ClipData
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.text.TextPaint
import android.text.TextUtils
import android.widget.Toast
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.util.Locale

internal suspend fun shareReport(context: Context, song: String, report: RunReport, image: Boolean) {
    val file = try {
        withContext(Dispatchers.IO) {
            val dir = File(context.cacheDir, "reports").apply { mkdirs() }
            val output = File(dir, if (image) "RecollectBeat.png" else "RecollectBeat.json")
            if (image) {
                val bitmap = Bitmap.createBitmap(1080, 900, Bitmap.Config.ARGB_8888)
                val canvas = Canvas(bitmap)
                canvas.drawColor(0xff14182a.toInt())
                val paint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                    color = 0xffebcc83.toInt()
                    typeface = Typeface.SERIF
                    textSize = 38f
                }
                val modCodes = report.mods.mapNotNull { ModId.fromWireId(it) }
                    .filter { it != ModId.AUTOPLAY }
                    .joinToString(" ") { mod ->
                        if (mod.isRate && report.modsRateLabel != null) "${mod.code} ${report.modsRateLabel}" else mod.code
                    }
                val multiplierTag = if (report.autoplay) null else report.scoreMultiplier
                    .takeIf { it.isFinite() && kotlin.math.abs(it - 1.0) > 1e-6 }
                    ?.let { modMultiplierValueLabel(it) }
                val headerSuffix = buildString {
                    if (report.autoplay) append("   ·   AUTO")
                    if (modCodes.isNotEmpty()) append("   ·   $modCodes")
                    if (multiplierTag != null) append("   ·   $multiplierTag")
                }
                canvas.drawText(
                    TextUtils.ellipsize(
                        "RecollectBeat   /   " + report.difficulty.uppercase(Locale.ROOT) + headerSuffix,
                        paint,
                        944f,
                        TextUtils.TruncateAt.END,
                    ).toString(),
                    68f,
                    90f,
                    paint,
                )
                canvas.drawRect(68f, 120f, 1012f, 123f, paint)
                paint.textSize = 60f
                canvas.drawText(TextUtils.ellipsize(song, paint, 930f, TextUtils.TruncateAt.END).toString(), 68f, 215f, paint)
                paint.textSize = 94f
                canvas.drawText(String.format(Locale.ROOT, "%s   %.2f%%", report.rank, report.achievement / 100.0), 68f, 350f, paint)
                paint.textSize = 46f
                paint.color = 0xfff5ecd9.toInt()
                val statusLabel = when (report.failureReason) {
                    "sudden_death" -> "FAILED (SD)"
                    "perfect" -> "FAILED (PF)"
                    else -> if (report.clear) "CLEAR" else "FAILED"
                }
                canvas.drawText("$statusLabel   ·   SCORE  ${report.score}", 68f, 430f, paint)
                val counts = report.counters
                val values = listOf(counts.just, counts.great, counts.good, counts.keep, counts.miss)
                values.forEachIndexed { index, count ->
                    val baseline = 530f + 70f * index
                    canvas.drawText(listOf("JUST", "GREAT", "GOOD", "KEEP", "MISS")[index], 68f, baseline, paint)
                    canvas.drawRect(300f, baseline - 26f, 300f + 510f * count / counts.total.coerceAtLeast(1), baseline - 10f, paint)
                    canvas.drawText(count.toString(), 865f, baseline, paint)
                }
                output.outputStream().use { if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) throw IOException() }
                bitmap.recycle()
            } else output.writeText(report.payload)
            output
        }
    } catch (error: Exception) {
        withContext(Dispatchers.Main) {
            Toast.makeText(context, error.localizedMessage ?: context.getString(R.string.analysis_unavailable), Toast.LENGTH_LONG).show()
        }
        return
    }
    try {
        val uri = FileProvider.getUriForFile(context, context.packageName + ".reports", file)
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = if (image) "image/png" else "application/json"
            putExtra(Intent.EXTRA_STREAM, uri)
            clipData = ClipData.newUri(context.contentResolver, file.name, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        val chooser = Intent.createChooser(intent, context.getString(R.string.analysis_share_title))
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        val activity = context.findActivity()
        if (activity != null) {
            activity.startActivity(chooser)
        } else {
            context.startActivity(chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    } catch (error: Exception) {
        withContext(Dispatchers.Main) {
            Toast.makeText(context, error.localizedMessage ?: context.getString(R.string.analysis_unavailable), Toast.LENGTH_LONG).show()
        }
    }
}

private tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.findActivity()
    else -> null
}
