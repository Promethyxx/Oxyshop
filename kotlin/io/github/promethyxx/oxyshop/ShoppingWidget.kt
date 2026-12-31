package io.github.promethyxx.oxyshop

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context

class ShoppingWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        refresh(context)
    }

    private companion object {
        init {
            System.loadLibrary("oxyshop_and")
        }

        @JvmStatic
        external fun refresh(context: Context)
    }
}
