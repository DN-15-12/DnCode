package dev.dncode.ide;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;

/** HTTPS downloads. Uses the platform stack so the system certificate store applies. */
final class Downloader {
    interface Progress {
        void update(long done, long total);
    }

    private Downloader() {
    }

    private static HttpURLConnection connect(String address) throws IOException {
        URL url = new URL(address);
        if (!"https".equals(url.getProtocol())) {
            throw new IOException("Hanya URL https yang diizinkan");
        }
        HttpURLConnection connection = (HttpURLConnection) url.openConnection();
        connection.setConnectTimeout(30_000);
        connection.setReadTimeout(60_000);
        int code = connection.getResponseCode();
        if (code != HttpURLConnection.HTTP_OK) {
            connection.disconnect();
            throw new IOException("Server menjawab HTTP " + code);
        }
        return connection;
    }

    static String fetchText(String address) throws IOException {
        HttpURLConnection connection = connect(address);
        try (InputStream in = connection.getInputStream()) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            SafBridge.copy(in, out, 8L * 1024 * 1024);
            return new String(out.toByteArray(), StandardCharsets.UTF_8);
        } finally {
            connection.disconnect();
        }
    }

    static void download(String address, File target, Progress progress) throws IOException {
        HttpURLConnection connection = connect(address);
        long total = connection.getContentLengthLong();
        try (InputStream in = connection.getInputStream(); OutputStream out = new FileOutputStream(target)) {
            byte[] buffer = new byte[64 * 1024];
            long done = 0;
            long reported = 0;
            int count;
            while ((count = in.read(buffer)) != -1) {
                out.write(buffer, 0, count);
                done += count;
                if (done - reported >= 1 << 20) {
                    reported = done;
                    progress.update(done, total);
                }
            }
        } finally {
            connection.disconnect();
        }
    }
}
