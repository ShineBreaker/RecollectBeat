package io.recollectbeat.player

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.toArgb
import org.json.JSONObject

/**
 * behind-notes 静态组件（歌曲信息、Mod 栏、自定义贴片）的软绘实现。
 *
 * 这些内容在游玩一局里几乎不变，因此只在输入签名变化时用 `android.graphics.Canvas` 画一次并上传，
 * 取代原来「Compose 录制 + `toLayer.toImageBitmap()` 主线程回读」的路径。十二项动态组件不走这里。
 */
internal class GameplayStaticUnder(
    private val context: Context,
    private val song: SongInfo,
    private val entry: SongEntry,
    private val mods: List<ModId>,
    private val metadata: HudState,
    private val replaying: Boolean,
    private val liveRate: String,
) : StudioStaticUnder {
    private val density: Float get() = context.resources.displayMetrics.density

    override fun key(id: String, props: JSONObject): Any? = when {
        id.startsWith("custom_widget:") -> props.toString()
        id == "song_info" -> listOf(
            entry.dir.absolutePath, entry.coverFile?.absolutePath.orEmpty(),
            song.title, song.artist, song.difficulty, song.level, props.toString(),
        )
        id == "active_mods" -> listOf(
            mods, replaying, metadata.autoplay, metadata.unranked,
            metadata.scoreMultiplier, metadata.scoreMultiplierRange,
            metadata.modsRateLabel.orEmpty(), liveRate, props.toString(),
        )
        else -> null
    }

    override fun supports(id: String): Boolean =
        id.startsWith("custom_widget:") || id == "song_info" || id == "active_mods"

    override fun paint(
        id: String,
        props: JSONObject,
        canvas: Canvas,
        width: Float,
        height: Float,
    ): Boolean = when {
        id.startsWith("custom_widget:") -> {
            paintSticker(canvas, props, width, height)
            true
        }
        id == "song_info" -> {
            paintSongInfo(canvas, props, width, height)
            true
        }
        id == "active_mods" -> {
            paintModStrip(canvas, width, height)
            true
        }
        else -> false
    }

    private fun textPaint(sp: Float, color: Int, bold: Boolean = true): Paint =
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            typeface = HudSerifCache.typeface(context, bold)
            textSize = sp * density
            this.color = color
        }

    /** 与 `OutlinedHudText` 一致的暗色描边加填充：纯白曲绘上也能看清。 */
    private fun drawOutlined(
        canvas: Canvas,
        text: String,
        x: Float,
        y: Float,
        paint: Paint,
        strokeWidth: Float = 1.6f,
    ) {
        val stroke = Paint(paint).apply {
            style = Paint.Style.STROKE
            this.strokeWidth = strokeWidth * density
            color = android.graphics.Color.argb(190, 6, 10, 22)
        }
        canvas.drawText(text, x, y, stroke)
        canvas.drawText(text, x, y, paint)
    }

    private fun ellipsize(text: String, paint: Paint, maxWidth: Float): String {
        if (maxWidth <= 0f || paint.measureText(text) <= maxWidth) return text
        var end = text.length
        while (end > 1 && paint.measureText(text, 0, end) + paint.measureText("…") > maxWidth) end--
        return text.substring(0, end) + "…"
    }

    /** `GameValuePill`：accent 14% 底 + accent 文字。返回左边界。 */
    private fun drawValuePill(
        canvas: Canvas,
        text: String,
        accent: Int,
        right: Float,
        height: Float,
    ): Float {
        val paint = textPaint(11f, accent)
        val padding = 9f * density
        val pillWidth = minOf(paint.measureText(text) + padding * 2, right).coerceAtLeast(0f)
        val left = (right - pillWidth).coerceAtLeast(0f)
        val pillHeight = minOf(22f * density, height)
        val rect = RectF(left, (height - pillHeight) / 2, left + pillWidth, (height + pillHeight) / 2)
        val background = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = accentAlpha(accent, 0.14f)
        }
        canvas.drawRoundRect(rect, 10f * density, 10f * density, background)
        paint.textAlign = Paint.Align.CENTER
        canvas.drawText(
            ellipsize(text, paint, pillWidth - padding * 2),
            rect.centerX(),
            rect.centerY() + paint.textSize * 0.36f,
            paint,
        )
        return left
    }

    /** `ModBadgePill`：深底 + accent 描边 + 金色文字。返回左边界。 */
    private fun drawBadgePill(
        canvas: Canvas,
        text: String,
        accent: Int,
        right: Float,
        height: Float,
    ): Float {
        val paint = textPaint(9f, GameTheme.Gold98.toArgb())
        val padding = 5f * density
        val pillWidth = minOf(paint.measureText(text) + padding * 2, right).coerceAtLeast(0f)
        val left = (right - pillWidth).coerceAtLeast(0f)
        val pillHeight = minOf(16f * density, height)
        val rect = RectF(left, (height - pillHeight) / 2, left + pillWidth, (height + pillHeight) / 2)
        val background = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.argb(204, 11, 15, 30)
        }
        canvas.drawRoundRect(rect, 6f * density, 6f * density, background)
        val border = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 0.7f * density
            color = accentAlpha(accent, 0.85f)
        }
        canvas.drawRoundRect(rect, 6f * density, 6f * density, border)
        paint.textAlign = Paint.Align.CENTER
        canvas.drawText(
            ellipsize(text, paint, pillWidth - padding * 2),
            rect.centerX(),
            rect.centerY() + paint.textSize * 0.36f,
            paint,
        )
        return left
    }

    private fun accentAlpha(color: Int, alpha: Float): Int = android.graphics.Color.argb(
        (alpha.coerceIn(0f, 1f) * 255f).toInt(),
        (color shr 16) and 0xff,
        (color shr 8) and 0xff,
        color and 0xff,
    )

    /** `SongBadge` 的 Canvas 版本：曲绘方图、难度徽标、曲名与曲师。 */
    private fun paintSongInfo(canvas: Canvas, props: JSONObject?, width: Float, height: Float) {
        val row = height
        var x = 0f
        if (props?.optBoolean("cover") == true) {
            val cover = entry.coverFile?.let(::decodeCover)?.asAndroidBitmap()
            if (cover != null) {
                val side = minOf(24f * density, row)
                val destination = RectF(x, (row - side) / 2, x + side, (row + side) / 2)
                canvas.drawBitmap(cover, null, destination, Paint(Paint.FILTER_BITMAP_FLAG))
                x += side + 5f * density
            }
        }
        if (props?.optBoolean("difficulty", true) != false) {
            val dv = difficultyVisual(song.difficulty)
            val badge = textPaint(11f, GameTheme.Gold98.toArgb())
            val label = ellipsize("${dv.shortTag} ${song.level ?: "?"}", badge, width - x)
            val badgeWidth = badge.measureText(label) + 12f * density
            val badgeHeight = minOf(18f * density, row)
            val rect = RectF(x, (row - badgeHeight) / 2, x + badgeWidth, (row + badgeHeight) / 2)
            val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = accentAlpha(dv.core.toArgb(), 0.78f)
            }
            canvas.drawRoundRect(rect, 7f * density, 7f * density, fill)
            badge.textAlign = Paint.Align.CENTER
            canvas.drawText(label, rect.centerX(), rect.centerY() + badge.textSize * 0.36f, badge)
            x = rect.right + 5f * density
        }
        val column = width - x
        if (column <= 0f) return
        val showTitle = props?.optBoolean("title", true) != false
        val showArtist = props?.optBoolean("artist") == true
        val title = textPaint(12f, GameTheme.GoldBright.toArgb())
        val artist = textPaint(10f, GameTheme.InkLight.toArgb(), bold = false)
        when {
            showTitle && showArtist -> {
                canvas.drawText(ellipsize(song.title, title, column), x, row * 0.42f, title)
                canvas.drawText(ellipsize(song.artist, artist, column), x, row * 0.86f, artist)
            }
            showTitle -> canvas.drawText(ellipsize(song.title, title, column), x, row * 0.62f, title)
            showArtist -> canvas.drawText(ellipsize(song.artist, artist, column), x, row * 0.62f, artist)
        }
    }

    /** `ModStrip` 的 Canvas 版本：右对齐的数值胶囊与 Mod 徽标。 */
    private fun paintModStrip(canvas: Canvas, width: Float, height: Float) {
        val gap = 4f * density
        val pills = ArrayList<Pair<String, Int>>(3)
        if (replaying) {
            pills += context.getString(R.string.play_replay_tag) to GameTheme.OpponentBlueLight.toArgb()
        }
        if (metadata.unranked) {
            pills += context.getString(R.string.play_ready_unranked_tag) to GameTheme.LocalPinkLight.toArgb()
        } else if (mods.any { it != ModId.AUTOPLAY }) {
            pills += metadata.scoreMultiplierLabel to GameTheme.GoldBright.toArgb()
        }
        val ramp = ModId.WIND_UP in mods || ModId.WIND_DOWN in mods
        if (ramp && liveRate.isNotEmpty()) {
            pills += liveRate to GameTheme.AmethystLight.toArgb()
        }
        var right = width
        for ((text, accent) in ModBadgePlanner.visible(mods, ramp).asReversed()) {
            right = drawBadgePill(canvas, text, accent, right, height) - gap
            if (right <= 0f) return
        }
        for ((text, accent) in pills.asReversed()) {
            right = drawValuePill(canvas, text, accent, right, height) - gap
            if (right <= 0f) break
        }
    }

    /** `custom_widget` 贴片：贴纸原图按 contain 铺进框，再叠一行文字。 */
    private fun paintSticker(canvas: Canvas, props: JSONObject, width: Float, height: Float) {
        val ref = props.stickerRef()
        if (ref != null) {
            val bitmap = runCatching { SkinStudio.sticker(context, ref) }.getOrNull()
            if (bitmap != null) {
                val scale = minOf(width / bitmap.width, height / bitmap.height)
                val drawWidth = bitmap.width * scale
                val drawHeight = bitmap.height * scale
                val left = (width - drawWidth) / 2
                val top = (height - drawHeight) / 2
                canvas.drawBitmap(
                    bitmap,
                    null,
                    RectF(left, top, left + drawWidth, top + drawHeight),
                    Paint(Paint.FILTER_BITMAP_FLAG),
                )
                bitmap.recycle()
            }
        }
        val text = props.optString("text")
        if (text.isNotEmpty()) {
            val paint = textPaint(14f, GameTheme.GoldBright.toArgb(), bold = false)
            drawOutlined(canvas, ellipsize(text, paint, width), 0f, height * 0.7f, paint)
        }
    }
}

/** 进程级衬线字型缓存：软绘对象每局重建也不会重复加载字体资源。 */
internal object HudSerifCache {
    @Volatile private var regularFace: Typeface? = null
    @Volatile private var boldFace: Typeface? = null

    private fun base(context: Context): Typeface {
        regularFace?.let { return it }
        val loaded = runCatching { context.resources.getFont(R.font.game_serif) }
            .getOrNull() ?: Typeface.SERIF
        regularFace = loaded
        return loaded
    }

    fun typeface(context: Context, bold: Boolean): Typeface {
        val base = base(context)
        if (!bold) return base
        boldFace?.let { return it }
        val created = Typeface.create(base, Typeface.BOLD)
        boldFace = created
        return created
    }
}

/** 决定 Mod 栏里显示哪几枚徽标：与 `ModStrip` 的 `maxVisible` 规则一致。 */
internal object ModBadgePlanner {
    const val MAX_VISIBLE = 3
    const val MAX_VISIBLE_RAMP = 2

    /** 返回 `(标签, 强调色)`，顺序与 `ActiveModBadges` 相同，溢出合并成 `+N`。 */
    fun visible(mods: List<ModId>, ramp: Boolean): List<Pair<String, Int>> {
        val limit = if (ramp) MAX_VISIBLE_RAMP else MAX_VISIBLE
        val shown = mods.take(limit.coerceAtLeast(0))
        val result = ArrayList<Pair<String, Int>>(shown.size + 1)
        for (mod in shown) result += mod.code to mod.category.accentColor().toArgb()
        val overflow = mods.size - shown.size
        if (overflow > 0) result += "+$overflow" to GameTheme.Gold.toArgb()
        return result
    }
}

/** 软绘贴图的像素边长：dp × density 四舍五入并钳制到 1..2048。 */
internal fun staticUnderPixelSize(dp: Float, density: Float): Int =
    (dp * density + 0.5f).toInt().coerceIn(1, 2048)
