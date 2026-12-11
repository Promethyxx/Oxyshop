package io.github.promethyxx.oxyshop;

import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.Context;

public class ShoppingWidget extends AppWidgetProvider {
    static {
        System.loadLibrary("oxyshop_and");
    }

    private static native void refresh(Context context);

    @Override
    public void onUpdate(Context context, AppWidgetManager manager, int[] ids) {
        refresh(context);
    }
}
