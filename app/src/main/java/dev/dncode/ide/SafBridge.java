package dev.dncode.ide;

import android.content.ContentResolver;
import android.content.Context;
import android.content.SharedPreferences;
import android.database.Cursor;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.widget.Toast;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Storage Access Framework bridge. cargo and rust-analyzer need real paths, so
 * user folders are copied into app storage and changes are written back.
 */
final class SafBridge {
    private static final ExecutorService IO = Executors.newSingleThreadExecutor();
    private static final long MAX_IMPORT_BYTES = 200L * 1024 * 1024;
    private static final int MAX_IMPORT_FILES = 5000;

    private static final class Entry {
        final String id;
        final String name;
        final boolean directory;

        Entry(String id, String name, boolean directory) {
            this.id = id;
            this.name = name;
            this.directory = directory;
        }
    }

    private interface Operation {
        void run() throws Exception;
    }

    private SafBridge() {
    }

    private static SharedPreferences links(Context context) {
        return context.getSharedPreferences("saf", Context.MODE_PRIVATE);
    }

    private static boolean safeName(String name) {
        return name != null && !name.isEmpty() && !name.contains("/") && !name.equals(".") && !name.equals("..");
    }

    private static File unique(File parent, String name) {
        String base = name.replaceAll("[^A-Za-z0-9_-]", "_");
        if (base.isEmpty()) {
            base = "proyek";
        }
        File candidate = new File(parent, base);
        for (int i = 2; candidate.exists(); i++) {
            candidate = new File(parent, base + "-" + i);
        }
        return candidate;
    }

    private static List<Entry> children(ContentResolver resolver, Uri tree, String parentId) throws IOException {
        Uri uri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, parentId);
        String[] columns = {Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE};
        try (Cursor cursor = resolver.query(uri, columns, null, null, null)) {
            if (cursor == null) {
                throw new IOException("Folder tidak bisa dibaca");
            }
            List<Entry> list = new ArrayList<>();
            while (cursor.moveToNext()) {
                list.add(new Entry(cursor.getString(0), cursor.getString(1),
                        Document.MIME_TYPE_DIR.equals(cursor.getString(2))));
            }
            return list;
        }
    }

    private static String displayName(ContentResolver resolver, Uri document) {
        String[] columns = {Document.COLUMN_DISPLAY_NAME};
        try (Cursor cursor = resolver.query(document, columns, null, null, null)) {
            if (cursor != null && cursor.moveToFirst() && cursor.getString(0) != null) {
                return cursor.getString(0);
            }
        }
        return "proyek";
    }

    static long copy(InputStream in, OutputStream out, long limit) throws IOException {
        try (InputStream input = in; OutputStream output = out) {
            if (input == null || output == null) {
                throw new IOException("File tidak bisa dibuka");
            }
            byte[] buffer = new byte[64 * 1024];
            long total = 0;
            int count;
            while ((count = input.read(buffer)) != -1) {
                total += count;
                if (total > limit) {
                    throw new IOException("Melebihi batas ukuran impor");
                }
                output.write(buffer, 0, count);
            }
            return total;
        }
    }

    static File importTree(Context context, Uri tree, File workspaces) throws IOException {
        ContentResolver resolver = context.getContentResolver();
        String rootId = DocumentsContract.getTreeDocumentId(tree);
        Uri rootDocument = DocumentsContract.buildDocumentUriUsingTree(tree, rootId);
        File target = unique(workspaces, displayName(resolver, rootDocument));
        if (!target.mkdirs()) {
            throw new IOException("Tidak bisa membuat folder " + target.getName());
        }
        try {
            copyChildren(resolver, tree, rootId, target, new long[2]);
        } catch (IOException | RuntimeException e) {
            deleteRecursively(target);
            throw e;
        }
        links(context).edit().putString("tree:" + target.getAbsolutePath(), tree.toString()).apply();
        return target;
    }

    /** budget[0] counts bytes, budget[1] counts files. */
    private static void copyChildren(ContentResolver resolver, Uri tree, String parentId, File target,
                                     long[] budget) throws IOException {
        for (Entry entry : children(resolver, tree, parentId)) {
            if (!safeName(entry.name)) {
                continue;
            }
            File out = new File(target, entry.name);
            if (entry.directory) {
                if (entry.name.equals("target") || entry.name.equals(".git")) {
                    continue;
                }
                if (!out.mkdirs() && !out.isDirectory()) {
                    throw new IOException("Tidak bisa membuat " + entry.name);
                }
                copyChildren(resolver, tree, entry.id, out, budget);
            } else {
                if (++budget[1] > MAX_IMPORT_FILES) {
                    throw new IOException("Folder berisi terlalu banyak file");
                }
                Uri document = DocumentsContract.buildDocumentUriUsingTree(tree, entry.id);
                budget[0] += copy(resolver.openInputStream(document), new FileOutputStream(out),
                        MAX_IMPORT_BYTES - budget[0]);
            }
        }
    }

    private static void deleteRecursively(File file) {
        File[] children = file.listFiles();
        if (children != null) {
            for (File child : children) {
                deleteRecursively(child);
            }
        }
        if (!file.delete()) {
            file.deleteOnExit();
        }
    }

    static File importFile(Context context, Uri document, File workspaces) throws IOException {
        ContentResolver resolver = context.getContentResolver();
        String name = displayName(resolver, document);
        if (!safeName(name)) {
            name = "file.rs";
        }
        int dot = name.lastIndexOf('.');
        File folder = unique(workspaces, "file-" + (dot > 0 ? name.substring(0, dot) : name));
        if (!folder.mkdirs()) {
            throw new IOException("Tidak bisa membuat folder kerja");
        }
        File out = new File(folder, name);
        copy(resolver.openInputStream(document), new FileOutputStream(out), MAX_IMPORT_BYTES);
        links(context).edit().putString("file:" + out.getAbsolutePath(), document.toString()).apply();
        return out;
    }

    /** Finds the original document of an imported path; optionally creates it. */
    private static Uri locate(Context context, String path, boolean create, boolean directory) throws Exception {
        String single = links(context).getString("file:" + path, null);
        if (single != null) {
            return directory ? null : Uri.parse(single);
        }
        ContentResolver resolver = context.getContentResolver();
        for (Map.Entry<String, ?> link : links(context).getAll().entrySet()) {
            String key = link.getKey();
            if (!key.startsWith("tree:") || !path.startsWith(key.substring(5) + "/")) {
                continue;
            }
            Uri tree = Uri.parse((String) link.getValue());
            String[] parts = path.substring(key.length() - 5 + 1).split("/");
            String id = DocumentsContract.getTreeDocumentId(tree);
            for (int i = 0; i < parts.length; i++) {
                Entry found = null;
                for (Entry child : children(resolver, tree, id)) {
                    if (child.name.equals(parts[i])) {
                        found = child;
                        break;
                    }
                }
                if (found != null) {
                    id = found.id;
                    continue;
                }
                if (!create) {
                    return null;
                }
                boolean folder = i < parts.length - 1 || directory;
                Uri created = DocumentsContract.createDocument(resolver,
                        DocumentsContract.buildDocumentUriUsingTree(tree, id),
                        folder ? Document.MIME_TYPE_DIR : "application/octet-stream", parts[i]);
                if (created == null) {
                    throw new IOException("Tidak bisa membuat " + parts[i]);
                }
                id = DocumentsContract.getDocumentId(created);
            }
            return DocumentsContract.buildDocumentUriUsingTree(tree, id);
        }
        return null;
    }

    private static void background(Context context, Operation operation) {
        IO.execute(() -> {
            try {
                operation.run();
            } catch (Exception e) {
                String message = "Folder asal tidak diperbarui: " + e.getMessage();
                new Handler(Looper.getMainLooper()).post(() ->
                        Toast.makeText(context.getApplicationContext(), message, Toast.LENGTH_LONG).show());
            }
        });
    }

    static void mirrorWrite(Context context, String path, String content) {
        background(context, () -> {
            Uri uri = locate(context, path, true, false);
            if (uri != null) {
                try (OutputStream out = context.getContentResolver().openOutputStream(uri, "wt")) {
                    if (out == null) {
                        throw new IOException("Dokumen tidak bisa ditulis");
                    }
                    out.write(content.getBytes(StandardCharsets.UTF_8));
                }
            }
        });
    }

    static void mirrorCreateDir(Context context, String path) {
        background(context, () -> locate(context, path, true, true));
    }

    static void mirrorDelete(Context context, String path) {
        background(context, () -> {
            // A single imported file is only unlinked, never deleted at its origin.
            if (links(context).contains("file:" + path)) {
                links(context).edit().remove("file:" + path).apply();
                return;
            }
            Uri uri = locate(context, path, false, false);
            if (uri != null) {
                DocumentsContract.deleteDocument(context.getContentResolver(), uri);
            }
        });
    }

    static void mirrorRename(Context context, String path, String newName) {
        background(context, () -> {
            if (links(context).contains("file:" + path)) {
                links(context).edit().remove("file:" + path).apply();
                return;
            }
            Uri uri = locate(context, path, false, false);
            if (uri != null) {
                DocumentsContract.renameDocument(context.getContentResolver(), uri, newName);
            }
        });
    }

    static void unlink(Context context, String project) {
        links(context).edit().remove("tree:" + project).apply();
    }

    static void exportTree(Context context, File project, Uri tree) throws IOException {
        ContentResolver resolver = context.getContentResolver();
        Uri root = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree));
        Uri folder = DocumentsContract.createDocument(resolver, root, Document.MIME_TYPE_DIR, project.getName());
        if (folder == null) {
            throw new IOException("Tidak bisa membuat folder tujuan");
        }
        exportChildren(resolver, project, folder);
    }

    private static void exportChildren(ContentResolver resolver, File dir, Uri parent) throws IOException {
        File[] files = dir.listFiles();
        if (files == null) {
            return;
        }
        for (File file : files) {
            boolean directory = file.isDirectory();
            if (directory && (file.getName().equals("target") || file.getName().equals(".git"))) {
                continue;
            }
            Uri child = DocumentsContract.createDocument(resolver, parent,
                    directory ? Document.MIME_TYPE_DIR : "application/octet-stream", file.getName());
            if (child == null) {
                throw new IOException("Tidak bisa membuat " + file.getName());
            }
            if (directory) {
                exportChildren(resolver, file, child);
            } else {
                copy(new FileInputStream(file), resolver.openOutputStream(child, "wt"), Long.MAX_VALUE);
            }
        }
    }
}
