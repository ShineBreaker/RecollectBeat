package io.recollectbeat.player

import android.content.Context
import androidx.annotation.PluralsRes
import androidx.annotation.StringRes

/** A user-visible message that is resolved with the current localized Context at display time. */
sealed interface UiText {
    data class Res(@get:StringRes val id: Int, val args: List<Any> = emptyList()) : UiText
    data class Plural(@get:PluralsRes val id: Int, val count: Int, val args: List<Any> = emptyList()) : UiText
    data class Raw(val text: String) : UiText
}

internal interface UiTextResources {
    fun getString(id: Int, args: List<Any>): String
    fun getQuantityString(id: Int, count: Int, args: List<Any>): String
}

private class ContextUiTextResources(private val context: Context) : UiTextResources {
    override fun getString(id: Int, args: List<Any>): String =
        if (args.isEmpty()) context.getString(id) else context.getString(id, *args.toTypedArray())

    override fun getQuantityString(id: Int, count: Int, args: List<Any>): String =
        if (args.isEmpty()) {
            context.resources.getQuantityString(id, count)
        } else {
            context.resources.getQuantityString(id, count, *args.toTypedArray())
        }
}

internal fun UiText.resolve(resources: UiTextResources): String = when (this) {
    is UiText.Raw -> text
    is UiText.Res -> {
        val resolved = args.map { if (it is UiText) it.resolve(resources) else it }
        resources.getString(id, resolved)
    }
    is UiText.Plural -> {
        val resolved = args.map { if (it is UiText) it.resolve(resources) else it }
        resources.getQuantityString(id, count, resolved)
    }
}

fun UiText.resolve(context: Context): String = resolve(ContextUiTextResources(context))
