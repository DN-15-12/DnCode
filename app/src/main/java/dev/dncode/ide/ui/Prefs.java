package dev.dncode.ide.ui;

import android.content.Context;
import android.content.SharedPreferences;

/** Settings that only affect the Android UI. */
public final class Prefs {
    private Prefs() {
    }

    public static SharedPreferences get(Context context) {
        return context.getSharedPreferences("ui", Context.MODE_PRIVATE);
    }

    public static String theme(Context context) {
        return get(context).getString("theme", "system");
    }

    public static int fontSize(Context context) {
        return get(context).getInt("fontSize", 14);
    }

    public static boolean wordWrap(Context context) {
        return get(context).getBoolean("wordWrap", false);
    }

    public static boolean autoSave(Context context) {
        return get(context).getBoolean("autoSave", true);
    }

    public static boolean autoSuggest(Context context) {
        return get(context).getBoolean("autoSuggest", true);
    }
}
