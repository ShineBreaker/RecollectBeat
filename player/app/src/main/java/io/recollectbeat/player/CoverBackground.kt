package io.recollectbeat.player

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import java.io.File
import kotlin.math.roundToInt

/** Matches `COVER_BACKGROUND_STYLE` (`u32::MAX - 1`) in rbrender; `-1` stays the default plain panel. */
internal const val COVER_BACKGROUND_STYLE_INT: Int = -2

/** Decoded cover pixels in RGBA8 byte order. Instances are compared by reference for cache identity. */
internal class CoverRgba(
    val width: Int,
    val height: Int,
    val pixels: ByteArray,
)

/**
 * Maps the user-facing blur level (`0..25`) to a pixel radius on an image whose long edge is
 * [imageMaxDim]. Level 0 means no blur; levels 1..25 scale linearly (about `2 * level` pixels on a
 * 1024px image), and the radius never exceeds one eighth of the shorter side.
 */
internal fun coverBlurPixelRadius(blurLevel: Int, imageMaxDim: Int): Int {
    val level = blurLevel.coerceIn(PlayerSettings.BG_BLUR_MIN, PlayerSettings.BG_BLUR_MAX)
    if (level == 0 || imageMaxDim <= 0) return 0
    val scaled = (level * imageMaxDim / 512f).roundToInt().coerceAtLeast(1)
    return scaled.coerceAtMost((imageMaxDim / 8).coerceAtLeast(1))
}

/**
 * Two rounds of separable sliding-window box blur (approximating Gaussian blur at O(W*H) cost
 * independent of [radius]). Pixels are RGBA8; alpha is preserved and [src] is never mutated.
 * [onPassBoundary] runs between passes so a coroutine caller can check cancellation promptly.
 */
internal fun blurCoverRgba(
    src: ByteArray,
    width: Int,
    height: Int,
    radius: Int,
    onPassBoundary: () -> Unit = {},
): ByteArray {
    require(src.size >= width * height * 4) { "RGBA buffer too small: ${src.size} for ${width}x$height" }
    if (radius <= 0 || width <= 0 || height <= 0) return src
    val r = radius.coerceAtMost(maxOf(width, height))
    var current = src.copyOf()
    val scratch = ByteArray(current.size)

    fun horizontalPass(input: ByteArray, output: ByteArray) {
        for (y in 0 until height) {
            val row = y * width * 4
            var sumR = 0
            var sumG = 0
            var sumB = 0
            var lo = 0
            var hi = -1
            for (x in 0 until width) {
                val nextLo = maxOf(0, x - r)
                val nextHi = minOf(width - 1, x + r)
                while (lo < nextLo) {
                    val i = row + lo * 4
                    sumR -= input[i].toInt() and 0xFF
                    sumG -= input[i + 1].toInt() and 0xFF
                    sumB -= input[i + 2].toInt() and 0xFF
                    lo++
                }
                while (hi < nextHi) {
                    hi++
                    val i = row + hi * 4
                    sumR += input[i].toInt() and 0xFF
                    sumG += input[i + 1].toInt() and 0xFF
                    sumB += input[i + 2].toInt() and 0xFF
                }
                val count = hi - lo + 1
                val o = row + x * 4
                output[o] = (sumR / count).toByte()
                output[o + 1] = (sumG / count).toByte()
                output[o + 2] = (sumB / count).toByte()
                output[o + 3] = input[o + 3]
            }
        }
    }

    fun verticalPass(input: ByteArray, output: ByteArray) {
        val stride = width * 4
        for (x in 0 until width) {
            val col = x * 4
            var sumR = 0
            var sumG = 0
            var sumB = 0
            var lo = 0
            var hi = -1
            for (y in 0 until height) {
                val nextLo = maxOf(0, y - r)
                val nextHi = minOf(height - 1, y + r)
                while (lo < nextLo) {
                    val i = col + lo * stride
                    sumR -= input[i].toInt() and 0xFF
                    sumG -= input[i + 1].toInt() and 0xFF
                    sumB -= input[i + 2].toInt() and 0xFF
                    lo++
                }
                while (hi < nextHi) {
                    hi++
                    val i = col + hi * stride
                    sumR += input[i].toInt() and 0xFF
                    sumG += input[i + 1].toInt() and 0xFF
                    sumB += input[i + 2].toInt() and 0xFF
                }
                val count = hi - lo + 1
                val o = col + y * stride
                output[o] = (sumR / count).toByte()
                output[o + 1] = (sumG / count).toByte()
                output[o + 2] = (sumB / count).toByte()
                output[o + 3] = input[o + 3]
            }
        }
    }

    repeat(2) {
        onPassBoundary()
        horizontalPass(current, scratch)
        onPassBoundary()
        verticalPass(scratch, current)
    }
    return current
}

/**
 * Session-scoped cover cache: holds one decoded source bitmap (bounded to [maxDimension] on the
 * long edge) and up to four blurred variants. Re-dragging the blur slider only re-runs the cheap
 * CPU blur instead of re-decoding the JPEG/PNG. Not thread-safe; call from one serial dispatcher.
 */
internal class CoverArtCache(private val maxDimension: Int = 1024) {
    private var rawKey: String? = null
    private var rawImage: CoverRgba? = null
    private val blurred = object : LinkedHashMap<Int, CoverRgba>(8, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Int, CoverRgba>): Boolean =
            size > 4
    }

    fun load(file: File, blurLevel: Int, onPassBoundary: () -> Unit = {}): CoverRgba? {
        val key = "${file.absolutePath}:${file.lastModified()}:${file.length()}"
        val raw = if (key == rawKey) {
            rawImage
        } else {
            decodeScaledRgba(file, maxDimension)?.also {
                rawKey = key
                rawImage = it
                blurred.clear()
            }
        } ?: return null

        val level = blurLevel.coerceIn(PlayerSettings.BG_BLUR_MIN, PlayerSettings.BG_BLUR_MAX)
        if (level == 0) return raw
        blurred[level]?.let { return it }
        val radius = coverBlurPixelRadius(level, maxOf(raw.width, raw.height))
        val out = blurCoverRgba(raw.pixels, raw.width, raw.height, radius, onPassBoundary)
        return CoverRgba(raw.width, raw.height, out).also { blurred[level] = it }
    }

    private fun decodeScaledRgba(file: File, maxDim: Int): CoverRgba? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= maxDim) {
            sample *= 2
        }
        val options = BitmapFactory.Options().apply {
            inSampleSize = sample
            inPreferredConfig = Bitmap.Config.ARGB_8888
        }
        val decoded = BitmapFactory.decodeFile(file.absolutePath, options) ?: return null
        val scale = minOf(1f, maxDim.toFloat() / maxOf(decoded.width, decoded.height))
        val targetW = (decoded.width * scale).roundToInt().coerceAtLeast(1)
        val targetH = (decoded.height * scale).roundToInt().coerceAtLeast(1)
        val bitmap = if (targetW != decoded.width || targetH != decoded.height) {
            val scaled = Bitmap.createScaledBitmap(decoded, targetW, targetH, true)
            if (scaled != decoded) decoded.recycle()
            scaled
        } else {
            decoded
        }
        val argb = IntArray(bitmap.width * bitmap.height)
        bitmap.getPixels(argb, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
        val w = bitmap.width
        val h = bitmap.height
        bitmap.recycle()
        val rgba = ByteArray(w * h * 4)
        var j = 0
        for (p in argb) {
            rgba[j++] = ((p shr 16) and 0xFF).toByte()
            rgba[j++] = ((p shr 8) and 0xFF).toByte()
            rgba[j++] = (p and 0xFF).toByte()
            // Gameplay backdrop is always opaque so transparent PNG edges never darken notes.
            rgba[j++] = 0xFF.toByte()
        }
        return CoverRgba(w, h, rgba)
    }
}
