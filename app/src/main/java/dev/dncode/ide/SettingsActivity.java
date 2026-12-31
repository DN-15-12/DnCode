package dev.dncode.ide;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.view.WindowManager;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;

import dev.dncode.ide.core.Core;
import dev.dncode.ide.ui.Prefs;
import dev.dncode.ide.ui.Ui;

public class SettingsActivity extends Activity {
    private static final int PICK_ARCHIVE = 7;
    private static final String CHANNEL = "https://static.rust-lang.org/dist/channel-rust-stable.toml";
    private static boolean installing;

    private Ui ui;
    private LinearLayout list;
    private TextView analyzer;
    private TextView toolchain;
    private TextView storage;
    private TextView progress;
    private CheckBox checkOnSave;
    private CheckBox clippy;
    private CheckBox memorySaver;
    private String archiveLayout = "dncode";

    private final Core.Listener listener = event -> {
        if (event.optString("type").equals("toolchain.progress")) {
            progress.setText(event.optString("message"));
        }
    };

    @Override
    protected void onCreate(Bundle state) {
        ui = Ui.of(this);
        setTheme(ui.theme());
        super.onCreate(state);
        if (state != null) {
            archiveLayout = state.getString("layout", "dncode");
        }
        ScrollView scroll = new ScrollView(this);
        scroll.setFitsSystemWindows(true);
        list = ui.column();
        list.setPadding(ui.dp(16), ui.dp(16), ui.dp(16), ui.dp(32));
        scroll.addView(list);

        heading("Tampilan dan editor");
        action("Tema", () -> ui.choose("Tema", new String[]{"Ikuti sistem", "Gelap", "Terang"}, i -> {
            Prefs.get(this).edit().putString("theme", new String[]{"system", "dark", "light"}[i]).apply();
            recreate();
        }));
        action("Ukuran font", () -> {
            String[] sizes = {"12", "13", "14", "15", "16", "18", "20"};
            ui.choose("Ukuran font", sizes, i ->
                    Prefs.get(this).edit().putInt("fontSize", Integer.parseInt(sizes[i])).apply());
        });
        preference("Bungkus baris panjang", "wordWrap", Prefs.wordWrap(this));
        preference("Simpan otomatis saat keluar", "autoSave", Prefs.autoSave(this));
        preference("Saran kode otomatis", "autoSuggest", Prefs.autoSuggest(this));

        heading("rust-analyzer");
        analyzer = info();
        checkOnSave = coreOption("Jalankan cargo check saat menyimpan (perlu toolchain)");
        clippy = coreOption("Gunakan clippy sebagai pengganti check");
        memorySaver = coreOption("Mode hemat memori");

        heading("Toolchain Rust");
        toolchain = info();
        action("Pasang rust-src resmi (analisis std)", () -> installOfficial("rust-src"));
        action("Pasang std Android resmi (harus seversi rustc)", () -> installOfficial("rust-std"));
        action("Pasang toolchain dari URL", this::installFromUrl);
        action("Impor arsip .tar.gz", () -> ui.choose("Jenis arsip",
                new String[]{"Toolchain DnCode", "Komponen resmi rust-lang"}, i -> {
                    archiveLayout = i == 0 ? "dncode" : "rust-dist";
                    startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT)
                            .addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), PICK_ARCHIVE);
                }));
        action("Hapus toolchain", () -> ui.confirm("Hapus toolchain?", "Semua komponen terpasang dihapus.",
                () -> Core.call("toolchain.remove", null, (data, error) -> {
                    if (error != null) {
                        ui.toast(error);
                    }
                    refresh();
                })));
        progress = info();

        heading("Penyimpanan");
        storage = info();
        setContentView(scroll);
        Core.addListener(listener);
        loadOptions();
        refresh();
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putString("layout", archiveLayout);
    }

    @Override
    protected void onDestroy() {
        Core.removeListener(listener);
        super.onDestroy();
    }

    private void heading(String text) {
        TextView view = ui.label(text, 18, ui.accent);
        view.setPadding(0, ui.dp(20), 0, ui.dp(6));
        list.addView(view);
    }

    private TextView info() {
        TextView view = ui.label("", 13, ui.muted);
        view.setTextIsSelectable(true);
        list.addView(view);
        return view;
    }

    private void action(String text, Runnable run) {
        list.addView(ui.button(text, v -> run.run()));
    }

    private void preference(String text, String key, boolean value) {
        CheckBox box = new CheckBox(this);
        box.setText(text);
        box.setChecked(value);
        box.setOnClickListener(v -> Prefs.get(this).edit().putBoolean(key, box.isChecked()).apply());
        list.addView(box);
    }

    private CheckBox coreOption(String text) {
        CheckBox box = new CheckBox(this);
        box.setText(text);
        box.setEnabled(false);
        box.setOnClickListener(v -> Core.call("settings.set", Core.args(
                "checkOnSave", checkOnSave.isChecked(),
                "checkCommand", clippy.isChecked() ? "clippy" : "check",
                "memorySaver", memorySaver.isChecked()), (data, error) -> {
            if (error != null) {
                ui.toast(error);
            } else {
                progress.setText("Berlaku setelah rust-analyzer dimulai ulang.");
            }
        }));
        list.addView(box);
        return box;
    }

    private void loadOptions() {
        Core.call("settings.get", null, (data, error) -> {
            if (error != null) {
                return;
            }
            JSONObject settings = (JSONObject) data;
            checkOnSave.setChecked(settings.optBoolean("checkOnSave"));
            clippy.setChecked(settings.optString("checkCommand").equals("clippy"));
            memorySaver.setChecked(settings.optBoolean("memorySaver"));
            checkOnSave.setEnabled(true);
            clippy.setEnabled(true);
            memorySaver.setEnabled(true);
        });
    }

    private static String orMissing(JSONObject object, String key) {
        return object.isNull(key) ? "belum terpasang" : object.optString(key);
    }

    private static String megabytes(long bytes) {
        return String.format(java.util.Locale.US, "%.1f MB", bytes / 1048576.0);
    }

    private void refresh() {
        Core.call("app.status", null, (data, error) -> {
            if (error != null) {
                analyzer.setText(error);
                return;
            }
            JSONObject status = (JSONObject) data;
            JSONObject ra = status.optJSONObject("analyzer");
            analyzer.setText(ra.optBoolean("installed")
                    ? "Versi: " + ra.optString("version")
                    : "Tidak ada di APK ini.");
            JSONObject tools = status.optJSONObject("toolchain");
            toolchain.setText("rustc: " + orMissing(tools, "rustc")
                    + "\ncargo: " + orMissing(tools, "cargo")
                    + "\nrustfmt: " + orMissing(tools, "rustfmt")
                    + "\nrust-src: " + (tools.optBoolean("rustSrc") ? "terpasang" : "belum terpasang")
                    + "\nstd Android: " + (tools.optBoolean("std") ? "terpasang" : "belum terpasang")
                    + "\nlinker: " + orMissing(tools, "linker")
                    + "\nLokasi: " + tools.optString("location"));
            JSONObject size = status.optJSONObject("storage");
            storage.setText("Proyek: " + megabytes(size.optLong("workspaces"))
                    + "\nToolchain: " + megabytes(size.optLong("toolchain"))
                    + "\nCache Cargo: " + megabytes(size.optLong("cargo"))
                    + "\nLokasi proyek: " + status.optString("workspaces"));
        });
    }

    private File archiveFile() throws IOException {
        return new File(getCacheDir().getCanonicalFile(), "component.tar.gz");
    }

    private boolean begin(String message) {
        if (installing) {
            ui.toast("Masih ada pemasangan yang berjalan");
            return false;
        }
        installing = true;
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        progress.setText(message);
        return true;
    }

    private void end(String message) {
        installing = false;
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        progress.setText(message);
        refresh();
    }

    private void install(File archive, String layout, String name, String version, String sha256) {
        JSONObject params = Core.args("archive", archive.getAbsolutePath(), "layout", layout,
                "name", name, "version", version);
        if (sha256 != null) {
            Core.put(params, "sha256", sha256);
        }
        Core.call("toolchain.install", params, (data, error) -> {
            if (!archive.delete()) {
                archive.deleteOnExit();
            }
            end(error == null ? "Terpasang: " + name : "Gagal: " + error);
        });
    }

    private void fetch(String url, String layout, String name, String version, String sha256) {
        new Thread(() -> {
            try {
                File archive = archiveFile();
                Downloader.download(url, archive, (done, total) -> runOnUiThread(() ->
                        progress.setText("Mengunduh " + name + ": " + megabytes(done)
                                + (total > 0 ? " / " + megabytes(total) : ""))));
                runOnUiThread(() -> install(archive, layout, name, version, sha256));
            } catch (IOException e) {
                runOnUiThread(() -> end("Unduhan gagal: " + e.getMessage()));
            }
        }).start();
    }

    private void installOfficial(String component) {
        if (!begin("Membaca manifest Rust stable…")) {
            return;
        }
        new Thread(() -> {
            try {
                String manifest = Downloader.fetchText(CHANNEL);
                runOnUiThread(() -> Core.call("toolchain.parseManifest", Core.args("manifest", manifest),
                        (data, error) -> {
                            if (error != null) {
                                end(error);
                                return;
                            }
                            JSONArray components = ((JSONObject) data).optJSONArray("components");
                            for (int i = 0; i < components.length(); i++) {
                                JSONObject c = components.optJSONObject(i);
                                if (c.optString("name").equals(component)) {
                                    fetch(c.optString("url"), "rust-dist", component,
                                            c.optString("version"), c.optString("sha256"));
                                    return;
                                }
                            }
                            end("Komponen " + component + " tidak ada di manifest");
                        }));
            } catch (IOException e) {
                runOnUiThread(() -> end("Manifest gagal diunduh: " + e.getMessage()));
            }
        }).start();
    }

    private void installFromUrl() {
        ui.prompt("URL arsip toolchain (https)", "https://", url ->
                ui.prompt("SHA-256 arsip", "", sha256 -> {
                    if (begin("Mengunduh…")) {
                        fetch(url, "dncode", "toolchain", "kustom", sha256);
                    }
                }));
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK_ARCHIVE || result != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        Uri uri = data.getData();
        String layout = archiveLayout;
        if (!begin("Menyalin arsip…")) {
            return;
        }
        new Thread(() -> {
            try {
                File archive = archiveFile();
                SafBridge.copy(getContentResolver().openInputStream(uri), new FileOutputStream(archive),
                        4L * 1024 * 1024 * 1024);
                runOnUiThread(() -> install(archive, layout, "impor", "lokal", null));
            } catch (IOException | RuntimeException e) {
                runOnUiThread(() -> end("Impor gagal: " + e.getMessage()));
            }
        }).start();
    }
}
