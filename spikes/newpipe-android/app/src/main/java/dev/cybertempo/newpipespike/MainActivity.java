package dev.cybertempo.newpipespike;

import android.app.Activity;
import android.graphics.Typeface;
import android.os.Build;
import android.os.Bundle;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.Locale;

import okhttp3.Request;
import okhttp3.Response;
import okhttp3.ResponseBody;

import org.schabi.newpipe.extractor.NewPipe;
import org.schabi.newpipe.extractor.ServiceList;
import org.schabi.newpipe.extractor.stream.AudioStream;
import org.schabi.newpipe.extractor.stream.DeliveryMethod;
import org.schabi.newpipe.extractor.stream.StreamInfo;

/**
 * M0 phone test: resolve a YouTube track with NewPipeExtractor, then fetch its audio
 * in 1 MiB Range chunks. Prints timings, formats and HTTP codes. Never prints stream URLs.
 */
public final class MainActivity extends Activity {
    private static final long CHUNK = 1L << 20;
    private static final int CHUNKS = 3;

    private TextView out;
    private OkDownloader downloader;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        downloader = new OkDownloader();
        NewPipe.init(downloader);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        int pad = (int) (16 * getResources().getDisplayMetrics().density);
        root.setPadding(pad, pad * 2, pad, pad);

        EditText input = new EditText(this);
        input.setHint("YouTube link or video ID");
        input.setText("Jb6gcoR266U"); // same track as the desktop tests
        input.setSingleLine(true);
        root.addView(input);

        Button run = new Button(this);
        run.setText("Run test");
        root.addView(run);

        out = new TextView(this);
        out.setTypeface(Typeface.MONOSPACE);
        out.setTextIsSelectable(true);
        ScrollView scroll = new ScrollView(this);
        scroll.addView(out);
        root.addView(scroll, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f));
        setContentView(root);

        run.setOnClickListener(v -> {
            run.setEnabled(false);
            out.setText("");
            String id = input.getText().toString().trim();
            new Thread(() -> {
                try {
                    test(id);
                } catch (Throwable t) {
                    log("FAIL " + t.getClass().getSimpleName() + ": " + redact(t.getMessage()));
                } finally {
                    runOnUiThread(() -> run.setEnabled(true));
                }
            }).start();
        });
    }

    private void test(String input) throws Exception {
        String url = input.startsWith("http") ? input : "https://www.youtube.com/watch?v=" + input;
        log("device " + Build.MANUFACTURER + " " + Build.MODEL + ", Android " + Build.VERSION.RELEASE
                + " (API " + Build.VERSION.SDK_INT + "), " + Build.SUPPORTED_ABIS[0]);
        log("extractor NewPipeExtractor v0.27.1");

        StreamInfo info = null;
        for (int attempt = 1; attempt <= 2; attempt++) {
            long t0 = System.nanoTime();
            info = StreamInfo.getInfo(ServiceList.YouTube, url);
            log(String.format(Locale.ROOT, "lookup %d (%s): %d ms", attempt,
                    attempt == 1 ? "cold" : "warm", ms(t0)));
        }
        log("title length " + info.getName().length() + " chars, duration " + info.getDuration() + " s");

        AudioStream best = null;
        for (AudioStream a : info.getAudioStreams()) {
            log(String.format(Locale.ROOT, "  audio %s %d kbps %s",
                    a.getFormat() == null ? "?" : a.getFormat().getName(),
                    a.getAverageBitrate(), a.getDeliveryMethod()));
            if (a.getDeliveryMethod() == DeliveryMethod.PROGRESSIVE_HTTP && a.isUrl()
                    && (best == null || a.getAverageBitrate() > best.getAverageBitrate())) {
                best = a;
            }
        }
        if (best == null) {
            log("FAIL no progressive audio stream");
            return;
        }
        log("picked " + (best.getFormat() == null ? "?" : best.getFormat().getName())
                + " " + best.getAverageBitrate() + " kbps");

        long total = 0;
        long tAll = System.nanoTime();
        for (int i = 0; i < CHUNKS; i++) {
            long start = i * CHUNK;
            Request req = new Request.Builder()
                    .url(best.getContent())
                    .header("User-Agent", OkDownloader.USER_AGENT)
                    .header("Range", "bytes=" + start + "-" + (start + CHUNK - 1))
                    .build();
            long t0 = System.nanoTime();
            try (Response r = downloader.client.newCall(req).execute()) {
                ResponseBody b = r.body();
                long n = b == null ? 0 : b.bytes().length;
                total += n;
                log(String.format(Locale.ROOT, "chunk %d: HTTP %d, %d bytes, %d ms", i, r.code(), n, ms(t0)));
                if (r.code() == 200) {
                    log("WARN server ignored the Range request and sent the whole file");
                } else if (r.code() != 206) {
                    log("FAIL chunk request refused");
                    return;
                }
                if (n < CHUNK) break;
            }
        }
        long elapsed = ms(tAll);
        log(String.format(Locale.ROOT, "fetched %d bytes in %d ms (%.0f KB/s)", total, elapsed,
                elapsed == 0 ? 0.0 : total / 1024.0 / (elapsed / 1000.0)));
        log("PASS");
    }

    private static long ms(long t0) {
        return (System.nanoTime() - t0) / 1_000_000;
    }

    /** Strips anything that looks like a URL so stream links never reach the screen. */
    private static String redact(String s) {
        return s == null ? "" : s.replaceAll("https?://\\S+", "<url>");
    }

    private void log(String line) {
        String safe = redact(line);
        runOnUiThread(() -> out.append(safe + "\n"));
    }
}
