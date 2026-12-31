package dev.dncode.ide;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.TextUtils;
import android.view.View;
import android.view.ViewGroup;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.ScrollView;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.regex.Pattern;

import dev.dncode.ide.core.Core;
import dev.dncode.ide.ui.Prefs;
import dev.dncode.ide.ui.Ui;
import io.github.rosemoe.sora.event.ContentChangeEvent;
import io.github.rosemoe.sora.lang.diagnostic.DiagnosticRegion;
import io.github.rosemoe.sora.lang.diagnostic.DiagnosticsContainer;
import io.github.rosemoe.sora.text.Content;
import io.github.rosemoe.sora.text.Cursor;
import io.github.rosemoe.sora.widget.CodeEditor;
import io.github.rosemoe.sora.widget.component.EditorAutoCompletion;

public class EditorActivity extends Activity {
    private static final int SAVE_COPY = 40;
    private static final int MAX_TABS = 10;
    private static final Pattern TRIGGER = Pattern.compile("(\\.|::|[A-Za-z_][A-Za-z0-9_]+)$");
    private static final String[] SYMBOLS = {"Tab", "{", "}", "(", ")", "[", "]", "<", ">", ";", ":", "::",
            "=", "->", "=>", "\"", "'", "&", "|", "!", "?", "#", "_", "/", ".", ","};

    private static final class Tab {
        String path;
        String name;
        CodeEditor editor;
        boolean dirty;
        boolean readOnly;
        boolean suggestPaused;
        /** Revision of the editor text; the core rejects older ones. */
        long edit;
    }

    private final Handler handler = new Handler(Looper.getMainLooper());
    private final List<Tab> tabs = new ArrayList<>();
    private final Set<String> opening = new HashSet<>();
    private final Map<String, JSONArray> diagnostics = new TreeMap<>();
    private final List<JSONObject> problemTargets = new ArrayList<>();
    private final List<JSONObject> entries = new ArrayList<>();
    private final StringBuilder output = new StringBuilder();
    private final Core.Listener listener = this::onCoreEvent;

    private Ui ui;
    private String root;
    private File browsing;
    private Tab active;
    private long jobId = -1;
    private boolean outputPending;
    private String copyContent;

    private TextView status;
    private TextView pathLabel;
    private TextView outputView;
    private TextView findStatus;
    private ScrollView outputScroll;
    private LinearLayout tabStrip;
    private LinearLayout drawer;
    private LinearLayout findBar;
    private LinearLayout panel;
    private FrameLayout editors;
    private ListView suggestions;
    private ListView problems;
    private ListView files;
    private EditText findField;
    private EditText replaceField;
    private CheckBox caseBox;
    private CheckBox regexBox;

    @Override
    protected void onCreate(Bundle state) {
        ui = Ui.of(this);
        setTheme(ui.theme());
        super.onCreate(state);
        root = getIntent().getStringExtra("root");
        if (root == null) {
            finish();
            return;
        }
        browsing = new File(root);
        setContentView(buildScreen());
        Core.addListener(listener);
        Core.call("project.open", Core.args("path", root), (data, error) -> {
            if (error != null) {
                ui.toast(error);
                finish();
                return;
            }
            JSONObject cargo = ((JSONObject) data).optJSONObject("cargo");
            if (cargo != null && cargo.has("error")) {
                appendOutput("Cargo.toml: " + cargo.optString("error"));
                showPanel(false);
            }
        });
        openInitial(getIntent().getStringExtra("file"));
        startAnalyzer();
        listFiles();
    }

    @Override
    protected void onPause() {
        super.onPause();
        if (Prefs.autoSave(this)) {
            saveAll(() -> {
            });
        }
    }

    @Override
    protected void onDestroy() {
        Core.removeListener(listener);
        handler.removeCallbacksAndMessages(null);
        boolean closing = isFinishing();
        for (Tab tab : tabs) {
            // When Android only recreates the screen, unsaved text stays in the core.
            if (closing) {
                Core.ordered("doc.close", Core.args("path", tab.path), null);
            }
            tab.editor.release();
        }
        tabs.clear();
        if (closing && root != null) {
            Core.lifecycle("lsp.stop", Core.args("path", root), null);
        }
        super.onDestroy();
    }

    @Override
    public void onBackPressed() {
        if (drawer.getVisibility() == View.VISIBLE) {
            drawer.setVisibility(View.GONE);
        } else if (suggestions.getVisibility() == View.VISIBLE) {
            hideSuggestions();
        } else if (findBar.getVisibility() == View.VISIBLE) {
            findBar.setVisibility(View.GONE);
        } else if (panel.getVisibility() == View.VISIBLE) {
            panel.setVisibility(View.GONE);
        } else if (!Prefs.autoSave(this) && anyDirty()) {
            ui.confirm("Keluar tanpa menyimpan?", "Perubahan yang belum disimpan akan hilang.", this::finish);
        } else {
            super.onBackPressed();
        }
    }

    // ----- layout -----

    private View buildScreen() {
        final int match = ViewGroup.LayoutParams.MATCH_PARENT;
        LinearLayout screen = ui.column();
        screen.setBackgroundColor(ui.bg);
        screen.setFitsSystemWindows(true);

        LinearLayout bar = ui.row();
        bar.addView(ui.button("File", v -> toggleDrawer()));
        TextView title = ui.label(new File(root).getName(), 16, ui.text);
        title.setSingleLine();
        title.setEllipsize(TextUtils.TruncateAt.END);
        bar.addView(title, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        bar.addView(ui.button("↶", v -> {
            if (editable() != null) {
                active.editor.undo();
            }
        }));
        bar.addView(ui.button("↷", v -> {
            if (editable() != null) {
                active.editor.redo();
            }
        }));
        bar.addView(ui.button("Simpan", v -> {
            if (editable() != null) {
                save(active, null);
            }
        }));
        bar.addView(ui.button("⋮", v -> showActions()));
        screen.addView(bar);

        status = ui.label("", 11, ui.muted);
        status.setSingleLine();
        status.setEllipsize(TextUtils.TruncateAt.END);
        status.setPadding(ui.dp(12), 0, ui.dp(12), ui.dp(4));
        status.setOnClickListener(v -> ui.show("Status rust-analyzer", status.getText().toString()));
        screen.addView(status);

        HorizontalScrollView tabScroll = new HorizontalScrollView(this);
        tabStrip = ui.row();
        tabScroll.addView(tabStrip);
        screen.addView(tabScroll);

        findBar = buildFindBar();
        screen.addView(findBar);

        FrameLayout center = new FrameLayout(this);
        editors = new FrameLayout(this);
        center.addView(editors, new FrameLayout.LayoutParams(match, match));
        drawer = buildDrawer();
        int width = Math.round(getResources().getDisplayMetrics().widthPixels * 0.82f);
        center.addView(drawer, new FrameLayout.LayoutParams(width, match));
        screen.addView(center, new LinearLayout.LayoutParams(match, 0, 1));

        suggestions = new ListView(this);
        suggestions.setBackgroundColor(ui.panel);
        suggestions.setVisibility(View.GONE);
        suggestions.setOnItemClickListener((parent, view, position, id) -> applySuggestion(position));
        screen.addView(suggestions, new LinearLayout.LayoutParams(match, ui.dp(168)));

        panel = buildPanel();
        screen.addView(panel, new LinearLayout.LayoutParams(match, ui.dp(220)));

        HorizontalScrollView symbolScroll = new HorizontalScrollView(this);
        symbolScroll.setBackgroundColor(ui.panel);
        LinearLayout symbols = ui.row();
        for (String symbol : SYMBOLS) {
            symbols.addView(ui.button(symbol, v -> {
                if (editable() != null) {
                    String text = symbol.equals("Tab") ? "    " : symbol;
                    active.editor.insertText(text, text.length());
                }
            }));
        }
        symbolScroll.addView(symbols);
        screen.addView(symbolScroll);
        return screen;
    }

    private LinearLayout buildFindBar() {
        LinearLayout box = ui.column();
        box.setBackgroundColor(ui.panel);
        box.setVisibility(View.GONE);
        LinearLayout first = ui.row();
        findField = new EditText(this);
        findField.setSingleLine();
        findField.setHint("Cari");
        first.addView(findField, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        first.addView(ui.button("↑", v -> find(true)));
        first.addView(ui.button("↓", v -> find(false)));
        first.addView(ui.button("✕", v -> box.setVisibility(View.GONE)));
        LinearLayout second = ui.row();
        replaceField = new EditText(this);
        replaceField.setSingleLine();
        replaceField.setHint("Ganti dengan");
        second.addView(replaceField, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        second.addView(ui.button("Ganti", v -> replaceCurrent()));
        second.addView(ui.button("Semua", v -> replaceAll()));
        LinearLayout third = ui.row();
        caseBox = new CheckBox(this);
        caseBox.setText("Aa");
        regexBox = new CheckBox(this);
        regexBox.setText("Regex");
        findStatus = ui.label("", 12, ui.muted);
        third.addView(caseBox);
        third.addView(regexBox);
        third.addView(findStatus);
        box.addView(first);
        box.addView(second);
        box.addView(third);
        return box;
    }

    private LinearLayout buildDrawer() {
        LinearLayout box = ui.column();
        box.setBackgroundColor(ui.panel);
        box.setClickable(true);
        box.setVisibility(View.GONE);
        pathLabel = ui.label("", 12, ui.muted);
        pathLabel.setPadding(ui.dp(12), ui.dp(8), ui.dp(12), 0);
        box.addView(pathLabel);
        LinearLayout buttons = ui.row();
        buttons.addView(ui.button("Naik", v -> {
            if (!browsing.getAbsolutePath().equals(root)) {
                browsing = browsing.getParentFile();
                listFiles();
            }
        }));
        buttons.addView(ui.button("+ File", v -> createEntry(false)));
        buttons.addView(ui.button("+ Folder", v -> createEntry(true)));
        box.addView(buttons);
        files = new ListView(this);
        files.setOnItemClickListener((parent, view, position, id) -> {
            JSONObject entry = entries.get(position);
            if (entry.optBoolean("dir")) {
                browsing = new File(entry.optString("path"));
                listFiles();
            } else {
                drawer.setVisibility(View.GONE);
                openFile(entry.optString("path"), -1, 0);
            }
        });
        files.setOnItemLongClickListener((parent, view, position, id) -> {
            entryMenu(entries.get(position));
            return true;
        });
        box.addView(files, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        return box;
    }

    private LinearLayout buildPanel() {
        LinearLayout box = ui.column();
        box.setBackgroundColor(ui.panel);
        box.setVisibility(View.GONE);
        LinearLayout buttons = ui.row();
        buttons.addView(ui.button("Masalah", v -> showPanel(true)));
        buttons.addView(ui.button("Output", v -> showPanel(false)));
        buttons.addView(ui.button("Hentikan", v -> {
            if (jobId >= 0) {
                Core.call("cargo.kill", Core.args("jobId", jobId), null);
            }
        }));
        buttons.addView(ui.button("✕", v -> box.setVisibility(View.GONE)));
        box.addView(buttons);
        FrameLayout body = new FrameLayout(this);
        problems = new ListView(this);
        problems.setOnItemClickListener((parent, view, position, id) -> {
            JSONObject target = problemTargets.get(position);
            openFile(target.optString("path"), target.optInt("line"), target.optInt("character"));
        });
        outputScroll = new ScrollView(this);
        outputView = ui.label("", 12, ui.text);
        outputView.setTypeface(Typeface.MONOSPACE);
        outputView.setTextIsSelectable(true);
        outputView.setPadding(ui.dp(10), 0, ui.dp(10), ui.dp(8));
        outputScroll.addView(outputView);
        body.addView(problems);
        body.addView(outputScroll);
        box.addView(body, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        return box;
    }

    private void showPanel(boolean showProblems) {
        panel.setVisibility(View.VISIBLE);
        problems.setVisibility(showProblems ? View.VISIBLE : View.GONE);
        outputScroll.setVisibility(showProblems ? View.GONE : View.VISIBLE);
    }

    private void showActions() {
        String[] names = {"Cari dan ganti", "Saran kode", "Info tipe", "Ke definisi", "Cari referensi",
                "Ganti nama simbol", "Format file", "Masalah", "Output", "cargo check", "cargo build",
                "cargo run", "cargo test", "Perintah cargo lain", "Info proyek", "Simpan sebagai",
                "Simpan salinan ke perangkat", "Mulai ulang rust-analyzer", "Pengaturan"};
        Runnable[] actions = {
                () -> {
                    findBar.setVisibility(View.VISIBLE);
                    findField.requestFocus();
                },
                () -> {
                    if (codeTab() != null) {
                        suggest(active, true);
                    }
                },
                this::hover,
                () -> locate("lsp.definition", "Definisi"),
                () -> locate("lsp.references", "Referensi"),
                this::rename,
                this::format,
                () -> showPanel(true),
                () -> showPanel(false),
                () -> cargo("check"),
                () -> cargo("build"),
                () -> cargo("run"),
                () -> cargo("test"),
                () -> ui.prompt("cargo …", "clippy", line -> cargo(line.split("\\s+"))),
                this::projectInfo,
                this::saveAs,
                this::saveCopy,
                this::startAnalyzer,
                () -> startActivity(new Intent(this, SettingsActivity.class)),
        };
        ui.choose("Aksi", names, index -> actions[index].run());
    }

    // ----- tabs and documents -----

    private String relative(String path) {
        return path.startsWith(root + "/") ? path.substring(root.length() + 1) : path;
    }

    private Tab find(String path) {
        for (Tab tab : tabs) {
            if (tab.path.equals(path)) {
                return tab;
            }
        }
        return null;
    }

    private Tab editable() {
        return active != null && !active.readOnly ? active : null;
    }

    private Tab codeTab() {
        Tab tab = editable();
        if (tab == null || !tab.path.endsWith(".rs")) {
            ui.toast("Buka file .rs milik proyek dulu");
            return null;
        }
        return tab;
    }

    private boolean anyDirty() {
        for (Tab tab : tabs) {
            if (tab.dirty) {
                return true;
            }
        }
        return false;
    }

    private void openInitial(String requested) {
        if (requested != null) {
            openFile(requested, -1, 0);
            return;
        }
        for (String candidate : new String[]{"src/main.rs", "src/lib.rs", "main.rs", "Cargo.toml"}) {
            File file = new File(root, candidate);
            if (file.isFile()) {
                openFile(file.getAbsolutePath(), -1, 0);
                return;
            }
        }
    }

    private void openFile(String path, int line, int column) {
        Tab existing = find(path);
        if (existing != null) {
            select(existing);
            if (line >= 0) {
                moveCursor(existing, line, column);
            }
            return;
        }
        if (tabs.size() >= MAX_TABS) {
            ui.toast("Tutup salah satu tab dulu");
            return;
        }
        if (!opening.add(path)) {
            return;
        }
        Core.ordered("doc.open", Core.args("path", path), (data, error) -> {
            opening.remove(path);
            if (isDestroyed()) {
                return;
            }
            if (error != null) {
                ui.toast(error);
                return;
            }
            Tab tab = createTab((JSONObject) data);
            select(tab);
            applyDiagnostics(tab);
            if (line >= 0) {
                moveCursor(tab, line, column);
            }
        });
    }

    private Tab createTab(JSONObject document) {
        Tab tab = new Tab();
        tab.path = document.optString("path");
        tab.name = new File(tab.path).getName();
        tab.readOnly = document.optBoolean("readOnly");
        tab.dirty = document.optBoolean("dirty");
        CodeEditor editor = new CodeEditor(this);
        Highlighting.apply(editor, ui.dark, tab.path.endsWith(".rs"));
        editor.setTypefaceText(Typeface.MONOSPACE);
        editor.setTypefaceLineNumber(Typeface.MONOSPACE);
        editor.setTextSize(Prefs.fontSize(this));
        editor.setTabWidth(4);
        editor.setWordwrap(Prefs.wordWrap(this));
        editor.getComponent(EditorAutoCompletion.class).setEnabled(false);
        editor.setText(document.optString("content"));
        editor.setEditable(!tab.readOnly);
        tab.editor = editor;
        // Subscribe after setText so that loading does not count as an edit.
        editor.subscribeEvent(ContentChangeEvent.class, (event, unsubscribe) -> onEdited(tab));
        tabs.add(tab);
        editors.addView(editor);
        return tab;
    }

    private void select(Tab tab) {
        active = tab;
        for (Tab other : tabs) {
            other.editor.setVisibility(other == tab ? View.VISIBLE : View.GONE);
        }
        tab.editor.requestFocus();
        hideSuggestions();
        refreshTabs();
    }

    private void refreshTabs() {
        tabStrip.removeAllViews();
        for (Tab tab : tabs) {
            String label = (tab.dirty ? "● " : "") + tab.name + (tab.readOnly ? " (baca saja)" : "");
            TextView view = ui.label(label, 13, tab == active ? ui.accent : ui.muted);
            view.setPadding(ui.dp(12), ui.dp(9), ui.dp(12), ui.dp(9));
            view.setOnClickListener(v -> select(tab));
            tabStrip.addView(view);
            if (tab == active) {
                TextView close = ui.label("✕", 13, ui.muted);
                close.setPadding(ui.dp(6), ui.dp(9), ui.dp(14), ui.dp(9));
                close.setContentDescription("Tutup " + tab.name);
                close.setOnClickListener(v -> closeTab(tab));
                tabStrip.addView(close);
            }
        }
    }

    private void closeTab(Tab tab) {
        if (!tab.dirty) {
            removeTab(tab);
            return;
        }
        new AlertDialog.Builder(this)
                .setTitle("Simpan " + tab.name + "?")
                .setPositiveButton("Simpan", (dialog, which) -> save(tab, () -> removeTab(tab)))
                .setNegativeButton("Buang", (dialog, which) -> removeTab(tab))
                .setNeutralButton("Batal", null)
                .show();
    }

    private void removeTab(Tab tab) {
        int index = tabs.indexOf(tab);
        if (index < 0) {
            return;
        }
        tabs.remove(index);
        editors.removeView(tab.editor);
        tab.editor.release();
        Core.ordered("doc.close", Core.args("path", tab.path), null);
        if (active == tab) {
            active = null;
            if (!tabs.isEmpty()) {
                select(tabs.get(Math.min(index, tabs.size() - 1)));
                return;
            }
        }
        refreshTabs();
    }

    private void dropTabsUnder(String path) {
        for (Tab tab : new ArrayList<>(tabs)) {
            if (tab.path.equals(path) || tab.path.startsWith(path + "/")) {
                removeTab(tab);
            }
        }
    }

    private void onEdited(Tab tab) {
        long revision = ++tab.edit;
        if (!tab.dirty) {
            tab.dirty = true;
            refreshTabs();
        }
        hideSuggestions();
        handler.postDelayed(() -> {
            if (revision != tab.edit || !tabs.contains(tab)) {
                return;
            }
            boolean paused = tab.suggestPaused;
            tab.suggestPaused = false;
            Core.ordered("doc.change", Core.args("path", tab.path,
                    "content", tab.editor.getText().toString(), "revision", revision), (data, error) -> {
                if (error != null || revision != tab.edit || !tabs.contains(tab)) {
                    return;
                }
                tab.dirty = ((JSONObject) data).optBoolean("dirty");
                refreshTabs();
                if (!paused && tab == active && Prefs.autoSuggest(this)) {
                    maybeSuggest(tab);
                }
            });
        }, 350);
    }

    private void save(Tab tab, Runnable after) {
        String content = tab.editor.getText().toString();
        long revision = tab.edit;
        Core.ordered("doc.save", Core.args("path", tab.path, "content", content, "revision", revision),
                (data, error) -> {
                    if (error != null) {
                        ui.toast("Gagal menyimpan " + tab.name + ": " + error);
                        return;
                    }
                    SafBridge.mirrorWrite(getApplicationContext(), tab.path, content);
                    if (revision == tab.edit) {
                        tab.dirty = false;
                        if (tabs.contains(tab)) {
                            refreshTabs();
                        }
                    }
                    if (after != null) {
                        after.run();
                    }
                });
    }

    private void saveAll(Runnable after) {
        List<Tab> pending = new ArrayList<>();
        for (Tab tab : tabs) {
            if (tab.dirty && !tab.readOnly) {
                pending.add(tab);
            }
        }
        if (pending.isEmpty()) {
            after.run();
            return;
        }
        int[] left = {pending.size()};
        for (Tab tab : pending) {
            save(tab, () -> {
                if (--left[0] == 0) {
                    after.run();
                }
            });
        }
    }

    private void saveAs() {
        Tab tab = editable();
        if (tab == null) {
            return;
        }
        ui.prompt("Simpan sebagai (relatif ke proyek)", relative(tab.path), name -> {
            String target = new File(root, name).getAbsolutePath();
            String content = tab.editor.getText().toString();
            Core.ordered("doc.saveAs", Core.args("path", target, "content", content), (data, error) -> {
                if (error != null) {
                    ui.toast(error);
                    return;
                }
                SafBridge.mirrorWrite(getApplicationContext(), target, content);
                listFiles();
                openFile(target, -1, 0);
            });
        });
    }

    private void saveCopy() {
        if (active == null) {
            return;
        }
        copyContent = active.editor.getText().toString();
        startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("application/octet-stream")
                .putExtra(Intent.EXTRA_TITLE, active.name), SAVE_COPY);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        String content = copyContent;
        if (request != SAVE_COPY || result != RESULT_OK || data == null || data.getData() == null
                || content == null) {
            return;
        }
        Uri uri = data.getData();
        new Thread(() -> {
            String message = "Salinan disimpan";
            try (OutputStream out = getContentResolver().openOutputStream(uri, "wt")) {
                if (out == null) {
                    throw new IOException("tujuan tidak bisa ditulis");
                }
                out.write(content.getBytes(StandardCharsets.UTF_8));
            } catch (IOException | RuntimeException e) {
                message = "Gagal menyimpan salinan: " + e.getMessage();
            }
            String shown = message;
            runOnUiThread(() -> ui.toast(shown));
        }).start();
    }

    /** Replaces the whole text as one edit, so a single undo restores it. */
    private void replaceContent(Tab tab, String next) {
        Content text = tab.editor.getText();
        if (next.contentEquals(text)) {
            return;
        }
        Cursor cursor = tab.editor.getCursor();
        int line = cursor.getLeftLine();
        int column = cursor.getLeftColumn();
        int last = text.getLineCount() - 1;
        tab.suggestPaused = true;
        text.replace(0, 0, last, text.getColumnCount(last), next);
        moveCursor(tab, line, column);
    }

    private void moveCursor(Tab tab, int line, int column) {
        Content text = tab.editor.getText();
        int safeLine = Math.max(0, Math.min(line, text.getLineCount() - 1));
        int safeColumn = Math.max(0, Math.min(column, text.getColumnCount(safeLine)));
        tab.editor.setSelection(safeLine, safeColumn);
    }

    // ----- language features -----

    private void startAnalyzer() {
        status.setText("Memulai rust-analyzer…");
        Core.lifecycle("lsp.start", Core.args("path", root), (data, error) -> {
            if (error != null) {
                status.setText(error);
            }
        });
    }

    private JSONObject at(Tab tab) {
        Cursor cursor = tab.editor.getCursor();
        return Core.args("path", tab.path, "content", tab.editor.getText().toString(), "revision", tab.edit,
                "line", cursor.getLeftLine(), "character", cursor.getLeftColumn());
    }

    private void maybeSuggest(Tab tab) {
        if (tab.readOnly || !tab.path.endsWith(".rs")) {
            return;
        }
        Cursor cursor = tab.editor.getCursor();
        if (cursor.isSelected()) {
            return;
        }
        String line = tab.editor.getText().getLine(cursor.getLeftLine()).toString();
        String before = line.substring(0, Math.min(cursor.getLeftColumn(), line.length()));
        if (TRIGGER.matcher(before).find() && !before.trim().startsWith("//")) {
            suggest(tab, false);
        }
    }

    private long suggestionRevision;

    private void suggest(Tab tab, boolean explicit) {
        long revision = tab.edit;
        Core.call("lsp.completion", at(tab), (data, error) -> {
            if (tab != active || revision != tab.edit) {
                return;
            }
            if (error != null) {
                if (explicit) {
                    ui.toast(error);
                }
                return;
            }
            JSONArray items = (JSONArray) data;
            List<String> labels = new ArrayList<>();
            for (int i = 0; i < items.length(); i++) {
                JSONObject item = items.optJSONObject(i);
                String detail = item.isNull("detail") ? "" : "   " + item.optString("detail");
                labels.add(item.optString("label") + detail);
            }
            if (labels.isEmpty()) {
                hideSuggestions();
                if (explicit) {
                    ui.toast("Tidak ada saran");
                }
                return;
            }
            suggestionRevision = revision;
            suggestions.setAdapter(ui.adapter(labels));
            suggestions.setVisibility(View.VISIBLE);
        });
    }

    private void hideSuggestions() {
        suggestions.setVisibility(View.GONE);
    }

    private void applySuggestion(int position) {
        Tab tab = active;
        hideSuggestions();
        if (tab == null || suggestionRevision != tab.edit) {
            return;
        }
        long revision = tab.edit;
        Core.call("lsp.applyCompletion", Core.put(at(tab), "index", position), (data, error) -> {
            if (error != null) {
                ui.toast(error);
                return;
            }
            if (revision != tab.edit || !tabs.contains(tab)) {
                return;
            }
            JSONObject result = (JSONObject) data;
            replaceContent(tab, result.optString("content"));
            JSONObject cursor = result.optJSONObject("cursor");
            moveCursor(tab, cursor.optInt("line"), cursor.optInt("character"));
        });
    }

    private void hover() {
        Tab tab = codeTab();
        if (tab == null) {
            return;
        }
        Core.call("lsp.hover", at(tab), (data, error) -> {
            if (isDestroyed()) {
                return;
            }
            if (error != null) {
                ui.toast(error);
                return;
            }
            String text = ((JSONObject) data).optString("text");
            ui.show("Info tipe", text.isEmpty() ? "Tidak ada informasi di posisi ini." : text);
        });
    }

    private void locate(String method, String heading) {
        Tab tab = codeTab();
        if (tab == null) {
            return;
        }
        Core.call(method, at(tab), (data, error) -> {
            if (isDestroyed()) {
                return;
            }
            if (error != null) {
                ui.toast(error);
                return;
            }
            JSONArray found = (JSONArray) data;
            if (found.length() == 0) {
                ui.toast("Tidak ditemukan");
                return;
            }
            if (found.length() == 1 && method.equals("lsp.definition")) {
                jump(found.optJSONObject(0));
                return;
            }
            String[] items = new String[found.length()];
            for (int i = 0; i < items.length; i++) {
                JSONObject location = found.optJSONObject(i);
                items[i] = relative(location.optString("path")) + ":" + (location.optInt("line") + 1)
                        + "\n" + location.optString("preview");
            }
            ui.choose(heading, items, index -> jump(found.optJSONObject(index)));
        });
    }

    private void jump(JSONObject location) {
        openFile(location.optString("path"), location.optInt("line"), location.optInt("character"));
    }

    private void rename() {
        Tab tab = codeTab();
        if (tab == null) {
            return;
        }
        ui.prompt("Nama baru", "", name -> saveAll(() ->
                Core.call("lsp.rename", Core.put(at(tab), "newName", name), (data, error) -> {
                    if (error != null) {
                        ui.toast(error);
                        return;
                    }
                    JSONArray changed = (JSONArray) data;
                    for (int i = 0; i < changed.length(); i++) {
                        JSONObject file = changed.optJSONObject(i);
                        String path = file.optString("path");
                        String content = file.optString("content");
                        if (!file.optBoolean("open")) {
                            SafBridge.mirrorWrite(getApplicationContext(), path, content);
                        } else if (find(path) != null) {
                            replaceContent(find(path), content);
                        }
                    }
                    ui.toast(changed.length() + " file diubah");
                })));
    }

    private void format() {
        Tab tab = codeTab();
        if (tab == null) {
            return;
        }
        long revision = tab.edit;
        Core.call("lsp.format", at(tab), (data, error) -> {
            if (error != null) {
                ui.toast("Format gagal (rustfmt harus terpasang): " + error);
            } else if (revision == tab.edit && tabs.contains(tab)) {
                replaceContent(tab, ((JSONObject) data).optString("content"));
            }
        });
    }

    // ----- find and replace (matching is done by the Rust core) -----

    private JSONObject searchArgs(String content) {
        return Core.args("content", content, "query", findField.getText().toString(),
                "regex", regexBox.isChecked(), "caseSensitive", caseBox.isChecked());
    }

    private void find(boolean backwards) {
        Tab tab = active;
        if (tab == null || findField.getText().length() == 0) {
            return;
        }
        long revision = tab.edit;
        Core.call("search.find", searchArgs(tab.editor.getText().toString()), (data, error) -> {
            if (error != null) {
                findStatus.setText(error);
                return;
            }
            if (revision != tab.edit || !tabs.contains(tab)) {
                return;
            }
            JSONArray matches = (JSONArray) data;
            int count = matches.length();
            if (count == 0) {
                findStatus.setText("Tidak ditemukan");
                return;
            }
            Cursor cursor = tab.editor.getCursor();
            int pick = backwards ? count - 1 : 0;
            for (int step = 0; step < count; step++) {
                int i = backwards ? count - 1 - step : step;
                JSONObject point = matches.optJSONObject(i).optJSONObject(backwards ? "end" : "start");
                int line = point.optInt("line");
                int column = point.optInt("character");
                boolean next = backwards
                        ? line < cursor.getLeftLine()
                        || (line == cursor.getLeftLine() && column <= cursor.getLeftColumn())
                        : line > cursor.getRightLine()
                        || (line == cursor.getRightLine() && column >= cursor.getRightColumn());
                if (next) {
                    pick = i;
                    break;
                }
            }
            JSONObject start = matches.optJSONObject(pick).optJSONObject("start");
            JSONObject end = matches.optJSONObject(pick).optJSONObject("end");
            tab.editor.setSelectionRegion(start.optInt("line"), start.optInt("character"),
                    end.optInt("line"), end.optInt("character"));
            findStatus.setText((pick + 1) + " / " + count);
        });
    }

    private void replaceCurrent() {
        Tab tab = editable();
        if (tab == null || findField.getText().length() == 0) {
            return;
        }
        Cursor cursor = tab.editor.getCursor();
        if (!cursor.isSelected()) {
            find(false);
            return;
        }
        int startLine = cursor.getLeftLine();
        int startColumn = cursor.getLeftColumn();
        int endLine = cursor.getRightLine();
        int endColumn = cursor.getRightColumn();
        Content text = tab.editor.getText();
        String selected = text.toString().substring(
                text.getCharIndex(startLine, startColumn), text.getCharIndex(endLine, endColumn));
        long revision = tab.edit;
        Core.call("search.replaceAll",
                Core.put(searchArgs(selected), "replacement", replaceField.getText().toString()),
                (data, error) -> {
                    if (error != null) {
                        findStatus.setText(error);
                        return;
                    }
                    if (revision != tab.edit || !tabs.contains(tab)) {
                        return;
                    }
                    JSONObject result = (JSONObject) data;
                    if (result.optInt("count") > 0) {
                        tab.suggestPaused = true;
                        tab.editor.getText().replace(startLine, startColumn, endLine, endColumn,
                                result.optString("content"));
                    }
                    find(false);
                });
    }

    private void replaceAll() {
        Tab tab = editable();
        if (tab == null || findField.getText().length() == 0) {
            return;
        }
        long revision = tab.edit;
        Core.call("search.replaceAll",
                Core.put(searchArgs(tab.editor.getText().toString()), "replacement",
                        replaceField.getText().toString()),
                (data, error) -> {
                    if (error != null) {
                        findStatus.setText(error);
                    } else if (revision == tab.edit && tabs.contains(tab)) {
                        JSONObject result = (JSONObject) data;
                        replaceContent(tab, result.optString("content"));
                        findStatus.setText(result.optInt("count") + " diganti");
                    }
                });
    }

    // ----- file explorer -----

    private void toggleDrawer() {
        boolean show = drawer.getVisibility() != View.VISIBLE;
        drawer.setVisibility(show ? View.VISIBLE : View.GONE);
        if (show) {
            listFiles();
        }
    }

    private void listFiles() {
        String dir = browsing.getAbsolutePath();
        Core.call("fs.list", Core.args("path", dir), (data, error) -> {
            if (error != null) {
                pathLabel.setText(error);
                return;
            }
            JSONArray list = (JSONArray) data;
            entries.clear();
            List<String> names = new ArrayList<>();
            for (int i = 0; i < list.length(); i++) {
                JSONObject entry = list.optJSONObject(i);
                entries.add(entry);
                names.add(entry.optString("name") + (entry.optBoolean("dir") ? "/" : ""));
            }
            pathLabel.setText(dir.equals(root) ? new File(root).getName() + "/" : relative(dir) + "/");
            files.setAdapter(ui.adapter(names));
        });
    }

    private void createEntry(boolean folder) {
        ui.prompt(folder ? "Nama folder baru" : "Nama file baru", "", name -> {
            if (name.contains("/")) {
                ui.toast("Nama tidak boleh berisi /");
                return;
            }
            String path = new File(browsing, name).getAbsolutePath();
            Core.call(folder ? "fs.createDir" : "fs.createFile", Core.args("path", path), (data, error) -> {
                if (error != null) {
                    ui.toast(error);
                    return;
                }
                if (folder) {
                    SafBridge.mirrorCreateDir(getApplicationContext(), path);
                } else {
                    SafBridge.mirrorWrite(getApplicationContext(), path, "");
                    drawer.setVisibility(View.GONE);
                    openFile(path, -1, 0);
                }
                listFiles();
            });
        });
    }

    private void entryMenu(JSONObject entry) {
        String path = entry.optString("path");
        String name = entry.optString("name");
        ui.choose(name, new String[]{"Ganti nama", "Hapus"}, choice -> {
            if (choice == 0) {
                ui.prompt("Nama baru", name, next -> {
                    if (next.contains("/")) {
                        ui.toast("Nama tidak boleh berisi /");
                        return;
                    }
                    String target = new File(browsing, next).getAbsolutePath();
                    saveAll(() -> Core.ordered("fs.rename", Core.args("from", path, "to", target),
                            (data, error) -> {
                                if (error != null) {
                                    ui.toast(error);
                                    return;
                                }
                                dropTabsUnder(path);
                                SafBridge.mirrorRename(getApplicationContext(), path, next);
                                listFiles();
                            }));
                });
                return;
            }
            ui.confirm("Hapus " + name + "?", "Termasuk perubahan yang belum disimpan. Tidak bisa dibatalkan.",
                    () -> {
                        dropTabsUnder(path);
                        Core.ordered("fs.delete", Core.args("path", path), (data, error) -> {
                            if (error != null) {
                                ui.toast(error);
                                return;
                            }
                            SafBridge.mirrorDelete(getApplicationContext(), path);
                            listFiles();
                        });
                    });
        });
    }

    // ----- cargo, diagnostics, events -----

    private void cargo(String... arguments) {
        saveAll(() -> {
            output.setLength(0);
            appendOutput("$ cargo " + TextUtils.join(" ", arguments));
            showPanel(false);
            JSONArray list = new JSONArray();
            for (String argument : arguments) {
                list.put(argument);
            }
            Core.call("cargo.run", Core.args("path", root, "args", list), (data, error) -> {
                if (error != null) {
                    appendOutput(error);
                } else {
                    jobId = ((JSONObject) data).optLong("jobId");
                }
            });
        });
    }

    private void projectInfo() {
        Core.call("project.info", Core.args("path", root), (data, error) -> {
            if (isDestroyed()) {
                return;
            }
            if (error != null) {
                ui.toast(error);
                return;
            }
            JSONObject info = (JSONObject) data;
            StringBuilder text = new StringBuilder("Anggota:\n");
            JSONArray members = info.optJSONArray("members");
            for (int i = 0; i < members.length(); i++) {
                text.append("  ").append(members.optJSONObject(i).optString("name")).append('\n');
            }
            text.append("\nDependensi:\n");
            JSONArray dependencies = info.optJSONArray("dependencies");
            for (int i = 0; i < dependencies.length(); i++) {
                JSONObject d = dependencies.optJSONObject(i);
                text.append("  ").append(d.optString("name")).append(' ').append(d.optString("spec"))
                        .append(" [").append(d.optString("kind")).append("]\n");
            }
            JSONArray locked = info.optJSONArray("locked");
            text.append("\nCargo.lock: ").append(locked.length()).append(" paket\n");
            for (int i = 0; i < locked.length(); i++) {
                JSONObject p = locked.optJSONObject(i);
                text.append("  ").append(p.optString("name")).append(' ').append(p.optString("version")).append('\n');
            }
            ui.show("Info proyek", text.toString());
        });
    }

    private void appendOutput(String line) {
        output.append(line).append('\n');
        if (output.length() > 60_000) {
            output.delete(0, output.length() - 40_000);
        }
        if (!outputPending) {
            outputPending = true;
            handler.postDelayed(() -> {
                outputPending = false;
                outputView.setText(output.toString());
                outputScroll.post(() -> outputScroll.fullScroll(View.FOCUS_DOWN));
            }, 150);
        }
    }

    private static int index(Content text, int line, int column) {
        int safeLine = Math.max(0, Math.min(line, text.getLineCount() - 1));
        int safeColumn = Math.max(0, Math.min(column, text.getColumnCount(safeLine)));
        return text.getCharIndex(safeLine, safeColumn);
    }

    private void applyDiagnostics(Tab tab) {
        DiagnosticsContainer container = new DiagnosticsContainer();
        JSONArray items = diagnostics.get(tab.path);
        Content text = tab.editor.getText();
        for (int i = 0; items != null && i < items.length(); i++) {
            JSONObject d = items.optJSONObject(i);
            int start = index(text, d.optInt("startLine"), d.optInt("startCol"));
            int end = index(text, d.optInt("endLine"), d.optInt("endCol"));
            if (end <= start) {
                end = Math.min(text.length(), start + 1);
            }
            int severity = d.optInt("severity");
            short level = severity == 1 ? DiagnosticRegion.SEVERITY_ERROR
                    : severity == 2 ? DiagnosticRegion.SEVERITY_WARNING : DiagnosticRegion.SEVERITY_TYPO;
            container.addDiagnostic(new DiagnosticRegion(start, end, level));
        }
        tab.editor.setDiagnostics(container);
    }

    private void refreshProblems() {
        problemTargets.clear();
        List<String> labels = new ArrayList<>();
        for (Map.Entry<String, JSONArray> file : diagnostics.entrySet()) {
            for (int i = 0; i < file.getValue().length(); i++) {
                JSONObject d = file.getValue().optJSONObject(i);
                String level = d.optInt("severity") == 1 ? "error"
                        : d.optInt("severity") == 2 ? "warning" : "info";
                labels.add(level + ": " + d.optString("message") + "\n" + relative(file.getKey()) + ":"
                        + (d.optInt("startLine") + 1));
                problemTargets.add(Core.args("path", file.getKey(), "line", d.optInt("startLine"),
                        "character", d.optInt("startCol")));
            }
        }
        problems.setAdapter(ui.adapter(labels));
    }

    private static String value(JSONObject event, String key) {
        return event.isNull(key) ? "" : event.optString(key);
    }

    private void onCoreEvent(JSONObject event) {
        switch (value(event, "type")) {
            case "lsp.status": {
                if (value(event, "state").equals("starting")) {
                    diagnostics.clear();
                    refreshProblems();
                    for (Tab tab : tabs) {
                        applyDiagnostics(tab);
                    }
                }
                status.setText(value(event, "state") + ": " + value(event, "message"));
                break;
            }
            case "lsp.health": {
                if (!value(event, "message").isEmpty()) {
                    status.setText(value(event, "message"));
                } else if (event.optBoolean("quiescent")) {
                    status.setText("rust-analyzer siap");
                }
                break;
            }
            case "lsp.progress":
                status.setText(event.optBoolean("done") ? "rust-analyzer siap" : value(event, "message"));
                break;
            case "lsp.message":
                ui.toast(value(event, "message"));
                break;
            case "lsp.log":
                appendOutput("[rust-analyzer] " + value(event, "message"));
                break;
            case "lsp.diagnostics": {
                String path = value(event, "path");
                JSONArray items = event.optJSONArray("items");
                if (items == null || items.length() == 0) {
                    diagnostics.remove(path);
                } else {
                    diagnostics.put(path, items);
                }
                Tab tab = find(path);
                if (tab != null) {
                    applyDiagnostics(tab);
                }
                refreshProblems();
                break;
            }
            case "process.output":
                appendOutput(value(event, "line"));
                break;
            case "process.exit": {
                jobId = -1;
                appendOutput(event.isNull("code") ? "Proses dihentikan"
                        : "Selesai, kode keluar " + event.optInt("code"));
                Core.ordered("doc.refresh", null, (data, error) -> {
                    if (error != null) {
                        return;
                    }
                    JSONArray changed = (JSONArray) data;
                    for (int i = 0; i < changed.length(); i++) {
                        JSONObject file = changed.optJSONObject(i);
                        Tab tab = find(value(file, "path"));
                        if (tab != null && !tab.dirty) {
                            replaceContent(tab, file.optString("content"));
                            SafBridge.mirrorWrite(getApplicationContext(), tab.path, file.optString("content"));
                        }
                    }
                });
                break;
            }
            default:
                break;
        }
    }
}
