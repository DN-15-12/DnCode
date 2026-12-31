package dev.dncode.ide;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;

import dev.dncode.ide.core.Core;
import dev.dncode.ide.ui.Prefs;
import dev.dncode.ide.ui.Ui;

public class HomeActivity extends Activity {
    private static final int PICK_TREE = 1;
    private static final int PICK_FILE = 2;
    private static final int PICK_EXPORT = 3;

    private Ui ui;
    private ListView recent;
    private JSONArray projects = new JSONArray();
    private String exportRoot;
    private String appliedTheme;

    @Override
    protected void onCreate(Bundle state) {
        ui = Ui.of(this);
        appliedTheme = Prefs.theme(this);
        setTheme(ui.theme());
        super.onCreate(state);
        if (state != null) {
            exportRoot = state.getString("exportRoot");
        }

        LinearLayout screen = ui.column();
        screen.setFitsSystemWindows(true);
        screen.setPadding(ui.dp(16), ui.dp(16), ui.dp(16), 0);
        screen.addView(ui.label("DnCode", 30, ui.text));
        screen.addView(ui.label("Editor Rust di Android", 14, ui.muted));
        screen.addView(ui.button("Proyek baru", v -> newProject()));
        screen.addView(ui.button("Buka folder", v ->
                startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), PICK_TREE)));
        screen.addView(ui.button("Buka file", v -> startActivityForResult(
                new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"),
                PICK_FILE)));
        screen.addView(ui.button("Pengaturan", v -> startActivity(new Intent(this, SettingsActivity.class))));

        TextView heading = ui.label("Proyek terbaru", 16, ui.text);
        heading.setPadding(0, ui.dp(16), 0, ui.dp(4));
        screen.addView(heading);
        TextView empty = ui.label("Belum ada proyek. Buat proyek baru atau buka folder.", 13, ui.muted);
        screen.addView(empty);
        recent = new ListView(this);
        recent.setEmptyView(empty);
        recent.setOnItemClickListener((parent, view, position, id) ->
                open(projects.optJSONObject(position).optString("path"), null));
        recent.setOnItemLongClickListener((parent, view, position, id) -> {
            projectMenu(projects.optJSONObject(position).optString("path"));
            return true;
        });
        screen.addView(recent, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        setContentView(screen);

        if (Core.initError() != null) {
            ui.show("Core tidak bisa dimulai", Core.initError());
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (!appliedTheme.equals(Prefs.theme(this))) {
            recreate();
            return;
        }
        refresh();
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putString("exportRoot", exportRoot);
    }

    private void refresh() {
        Core.call("project.recent", null, (data, error) -> {
            if (error != null) {
                return;
            }
            projects = (JSONArray) data;
            List<String> names = new ArrayList<>();
            for (int i = 0; i < projects.length(); i++) {
                names.add(projects.optJSONObject(i).optString("name"));
            }
            recent.setAdapter(ui.adapter(names));
        });
    }

    private void open(String root, String file) {
        startActivity(new Intent(this, EditorActivity.class).putExtra("root", root).putExtra("file", file));
    }

    private void newProject() {
        LinearLayout form = ui.column();
        form.setPadding(ui.dp(20), 0, ui.dp(20), 0);
        EditText name = new EditText(this);
        name.setSingleLine();
        name.setHint("nama-proyek");
        CheckBox library = new CheckBox(this);
        library.setText("Library (src/lib.rs)");
        form.addView(name);
        form.addView(library);
        new AlertDialog.Builder(this)
                .setTitle("Proyek Cargo baru")
                .setView(form)
                .setPositiveButton("Buat", (dialog, which) -> Core.call("project.create",
                        Core.args("name", name.getText().toString().trim(), "library", library.isChecked()),
                        (data, error) -> {
                            if (error != null) {
                                ui.toast(error);
                            } else {
                                open(((JSONObject) data).optString("path"), null);
                            }
                        }))
                .setNegativeButton("Batal", null)
                .show();
    }

    private void projectMenu(String root) {
        ui.choose(new File(root).getName(), new String[]{"Ekspor ke folder", "Hapus dari DnCode"}, choice -> {
            if (choice == 0) {
                exportRoot = root;
                startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), PICK_EXPORT);
                return;
            }
            ui.confirm("Hapus proyek?", "Salinan di penyimpanan DnCode akan dihapus. Folder asal tidak diubah.",
                    () -> Core.call("project.delete", Core.args("path", root), (data, error) -> {
                        if (error != null) {
                            ui.toast(error);
                        } else {
                            SafBridge.unlink(this, root);
                            refresh();
                        }
                    }));
        });
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (result != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        Uri uri = data.getData();
        int flags = data.getFlags()
                & (Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        try {
            getContentResolver().takePersistableUriPermission(uri, flags);
        } catch (SecurityException | IllegalArgumentException ignored) {
            // The provider offers only a temporary grant; importing still works.
        }
        AlertDialog busy = new AlertDialog.Builder(this).setMessage("Menyalin file…").setCancelable(false).show();
        String exporting = exportRoot;
        new Thread(() -> {
            String root = null;
            String file = null;
            String failure = null;
            try {
                if (request == PICK_TREE) {
                    root = SafBridge.importTree(this, uri, Core.workspaces(this)).getAbsolutePath();
                } else if (request == PICK_FILE) {
                    File imported = SafBridge.importFile(this, uri, Core.workspaces(this));
                    root = imported.getParent();
                    file = imported.getAbsolutePath();
                } else if (request == PICK_EXPORT && exporting != null) {
                    SafBridge.exportTree(this, new File(exporting), uri);
                }
            } catch (IOException | RuntimeException e) {
                failure = e.getMessage();
            }
            String openRoot = root;
            String openFile = file;
            String error = failure;
            runOnUiThread(() -> {
                if (isDestroyed()) {
                    return;
                }
                busy.dismiss();
                if (error != null) {
                    ui.toast("Gagal: " + error);
                } else if (openRoot != null) {
                    open(openRoot, openFile);
                } else {
                    ui.toast("Ekspor selesai");
                }
            });
        }).start();
    }
}
