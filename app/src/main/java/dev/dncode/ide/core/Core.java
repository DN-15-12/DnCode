package dev.dncode.ide.core;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Thread-safe access to the Rust core. All callbacks run on the main thread. */
public final class Core {
    public interface Callback {
        void done(Object data, String error);
    }

    public interface Listener {
        void onEvent(JSONObject event);
    }

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    /** Document writes must reach the core in the order the user made them. */
    private static final ExecutorService ORDERED = Executors.newSingleThreadExecutor();
    /** Start and stop of rust-analyzer must not overtake each other. */
    private static final ExecutorService LIFECYCLE = Executors.newSingleThreadExecutor();
    private static final ExecutorService POOL = Executors.newCachedThreadPool();
    private static final CopyOnWriteArrayList<Listener> LISTENERS = new CopyOnWriteArrayList<>();
    private static volatile String initError = "Core belum siap";
    private static boolean initialised;

    private Core() {
    }

    public static synchronized void init(Context context) {
        if (initialised) {
            return;
        }
        initialised = true;
        try {
            System.loadLibrary("dncode");
            JSONObject config = args(
                    "filesDir", context.getFilesDir().getCanonicalPath(),
                    "cacheDir", context.getCacheDir().getCanonicalPath(),
                    "nativeLibDir", context.getApplicationInfo().nativeLibraryDir);
            JSONObject response = new JSONObject(NativeCore.nativeInit(config.toString()));
            if (!response.optBoolean("ok")) {
                initError = response.getJSONObject("error").getString("message");
                return;
            }
        } catch (UnsatisfiedLinkError e) {
            initError = "libdncode.so tidak ada di APK ini. Bangun lewat workflow build-apk.";
            return;
        } catch (IOException | JSONException e) {
            initError = "Core gagal dimulai: " + e.getMessage();
            return;
        }
        initError = null;
        Thread pump = new Thread(Core::pumpEvents, "dncode-events");
        pump.setDaemon(true);
        pump.start();
    }

    public static String initError() {
        return initError;
    }

    /** Canonical path, so it matches the paths the core returns. */
    public static File workspaces(Context context) throws IOException {
        return new File(context.getFilesDir().getCanonicalFile(), "workspaces");
    }

    private static void pumpEvents() {
        while (true) {
            String next = NativeCore.nativeNextEvent(1000);
            if (next == null) {
                continue;
            }
            List<JSONObject> batch = new ArrayList<>();
            while (next != null) {
                try {
                    batch.add(new JSONObject(next));
                } catch (JSONException ignored) {
                    // A malformed event is dropped; requests report their own errors.
                }
                next = batch.size() < 200 ? NativeCore.nativeNextEvent(0) : null;
            }
            MAIN.post(() -> {
                for (JSONObject event : batch) {
                    for (Listener listener : LISTENERS) {
                        listener.onEvent(event);
                    }
                }
            });
        }
    }

    public static void addListener(Listener listener) {
        LISTENERS.addIfAbsent(listener);
    }

    public static void removeListener(Listener listener) {
        LISTENERS.remove(listener);
    }

    public static JSONObject args(Object... pairs) {
        JSONObject object = new JSONObject();
        for (int i = 0; i + 1 < pairs.length; i += 2) {
            put(object, (String) pairs[i], pairs[i + 1]);
        }
        return object;
    }

    public static JSONObject put(JSONObject object, String key, Object value) {
        try {
            object.put(key, value);
        } catch (JSONException e) {
            throw new IllegalArgumentException(e);
        }
        return object;
    }

    public static void call(String method, JSONObject params, Callback callback) {
        submit(POOL, method, params, callback);
    }

    public static void ordered(String method, JSONObject params, Callback callback) {
        submit(ORDERED, method, params, callback);
    }

    public static void lifecycle(String method, JSONObject params, Callback callback) {
        submit(LIFECYCLE, method, params, callback);
    }

    private static void submit(ExecutorService executor, String method, JSONObject params, Callback callback) {
        executor.execute(() -> {
            Object data = null;
            String error = initError;
            if (error == null) {
                try {
                    JSONObject request = args("method", method, "params", params == null ? new JSONObject() : params);
                    JSONObject response = new JSONObject(NativeCore.nativeCall(request.toString()));
                    if (response.getBoolean("ok")) {
                        data = response.opt("data");
                    } else {
                        error = response.getJSONObject("error").getString("message");
                    }
                } catch (JSONException e) {
                    error = "Respons core tidak valid: " + e.getMessage();
                }
            }
            if (callback != null) {
                Object result = data;
                String failure = error;
                MAIN.post(() -> callback.done(result, failure));
            }
        });
    }
}
