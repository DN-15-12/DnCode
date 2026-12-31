package dev.dncode.ide.ui;

import android.app.AlertDialog;
import android.content.Context;
import android.content.res.Configuration;
import android.graphics.Typeface;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ArrayAdapter;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import java.util.List;
import java.util.function.Consumer;
import java.util.function.IntConsumer;

import dev.dncode.ide.R;

/** "Oxide" palette (slate and verdigris) and small view factories. */
public final class Ui {
    public final Context context;
    public final boolean dark;
    public final int bg;
    public final int panel;
    public final int text;
    public final int muted;
    public final int accent;

    private Ui(Context context, boolean dark) {
        this.context = context;
        this.dark = dark;
        bg = dark ? 0xFF182026 : 0xFFF7F9F9;
        panel = dark ? 0xFF212B33 : 0xFFECF1F1;
        text = dark ? 0xFFE3EAEC : 0xFF1B252C;
        muted = dark ? 0xFF93A4AD : 0xFF5C6C75;
        accent = dark ? 0xFF5CC2AE : 0xFF1F7A6C;
    }

    public static Ui of(Context context) {
        String choice = Prefs.theme(context);
        boolean night = (context.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        return new Ui(context, choice.equals("dark") || (choice.equals("system") && night));
    }

    public int theme() {
        return dark ? R.style.DnCode_Dark : R.style.DnCode_Light;
    }

    public int dp(int value) {
        return Math.round(value * context.getResources().getDisplayMetrics().density);
    }

    public LinearLayout row() {
        LinearLayout layout = new LinearLayout(context);
        layout.setOrientation(LinearLayout.HORIZONTAL);
        return layout;
    }

    public LinearLayout column() {
        LinearLayout layout = new LinearLayout(context);
        layout.setOrientation(LinearLayout.VERTICAL);
        return layout;
    }

    public TextView label(String value, float sp, int color) {
        TextView view = new TextView(context);
        view.setText(value);
        view.setTextSize(sp);
        view.setTextColor(color);
        return view;
    }

    public Button button(String value, View.OnClickListener listener) {
        Button button = new Button(context, null, android.R.attr.borderlessButtonStyle);
        button.setText(value);
        button.setAllCaps(false);
        button.setTextColor(accent);
        button.setMinWidth(dp(44));
        button.setMinimumWidth(dp(44));
        button.setPadding(dp(10), 0, dp(10), 0);
        button.setOnClickListener(listener);
        return button;
    }

    public ArrayAdapter<String> adapter(List<String> items) {
        return new ArrayAdapter<String>(context, android.R.layout.simple_list_item_1, items) {
            @Override
            public View getView(int position, View convert, ViewGroup parent) {
                TextView view = (TextView) super.getView(position, convert, parent);
                view.setTextSize(13);
                view.setTextColor(text);
                view.setTypeface(Typeface.MONOSPACE);
                view.setMaxLines(3);
                return view;
            }
        };
    }

    public void toast(String message) {
        Toast.makeText(context, message, Toast.LENGTH_LONG).show();
    }

    public void prompt(String title, String initial, Consumer<String> onOk) {
        EditText input = new EditText(context);
        input.setSingleLine();
        input.setText(initial);
        input.setSelectAllOnFocus(true);
        new AlertDialog.Builder(context)
                .setTitle(title)
                .setView(input)
                .setPositiveButton("OK", (dialog, which) -> {
                    String value = input.getText().toString().trim();
                    if (!value.isEmpty()) {
                        onOk.accept(value);
                    }
                })
                .setNegativeButton("Batal", null)
                .show();
    }

    public void confirm(String title, String message, Runnable onOk) {
        new AlertDialog.Builder(context)
                .setTitle(title)
                .setMessage(message)
                .setPositiveButton("Lanjutkan", (dialog, which) -> onOk.run())
                .setNegativeButton("Batal", null)
                .show();
    }

    public void choose(String title, String[] items, IntConsumer onPick) {
        new AlertDialog.Builder(context)
                .setTitle(title)
                .setItems(items, (dialog, which) -> onPick.accept(which))
                .show();
    }

    public void show(String title, String message) {
        TextView view = label(message, 13, text);
        view.setTypeface(Typeface.MONOSPACE);
        view.setTextIsSelectable(true);
        view.setPadding(dp(20), dp(8), dp(20), dp(8));
        android.widget.ScrollView scroll = new android.widget.ScrollView(context);
        scroll.addView(view);
        new AlertDialog.Builder(context)
                .setTitle(title)
                .setView(scroll)
                .setPositiveButton("Tutup", null)
                .show();
    }
}
