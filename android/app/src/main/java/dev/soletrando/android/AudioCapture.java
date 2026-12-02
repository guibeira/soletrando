package dev.soletrando.android;

import android.annotation.SuppressLint;
import android.media.AudioFormat;
import android.media.AudioRecord;
import android.media.MediaRecorder;
import android.os.Handler;

import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;

final class AudioCapture {
    private static final int RATE = 16_000;
    private static final int FRAME = RATE / 25;

    interface Listener {
        void level(float level, int seconds);
        void complete(byte[] wav, String error);
    }

    private final Handler ui;
    private final Listener listener;
    private final int limit;
    private volatile boolean stopping;
    private volatile boolean cancelled;

    AudioCapture(Handler ui, Listener listener) {
        this(ui, listener, 60);
    }

    AudioCapture(Handler ui, Listener listener, int seconds) {
        this.ui = ui;
        this.listener = listener;
        limit = RATE * seconds;
    }

    void start() { new Thread(this::record, "soletrando-microphone").start(); }
    void stop() { stopping = true; }
    void cancel() { cancelled = true; stop(); }

    @SuppressLint("MissingPermission") // The visible floating control checks the runtime grant first.
    private void record() {
        if (cancelled) return;
        AudioRecord recorder = null;
        try {
            int minimum = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT);
            if (minimum <= 0) throw new IllegalStateException("Unsupported microphone format");
            recorder = new AudioRecord.Builder().setAudioSource(MediaRecorder.AudioSource.VOICE_RECOGNITION)
                    .setAudioFormat(new AudioFormat.Builder().setSampleRate(RATE)
                            .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT).build())
                    .setBufferSizeInBytes(Math.max(minimum, FRAME * 8)).build();
            if (cancelled) return;
            recorder.startRecording();
            if (recorder.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) {
                throw new IllegalStateException("Microphone did not start");
            }

            ByteArrayOutputStream pcm = new ByteArrayOutputStream();
            short[] samples = new short[FRAME];
            byte[] frame = new byte[FRAME * 2];
            int spokenSamples = 0;
            float smoothLevel = 0;
            while (!stopping && pcm.size() / 2 < limit) {
                int read = recorder.read(samples, 0, Math.min(FRAME, limit - pcm.size() / 2),
                        AudioRecord.READ_BLOCKING);
                if (read <= 0) throw new IllegalStateException("Microphone stopped providing audio");
                double squares = 0;
                for (int i = 0; i < read; i++) {
                    short sample = samples[i];
                    frame[i * 2] = (byte) sample;
                    frame[i * 2 + 1] = (byte) (sample >> 8);
                    if (Math.abs((int) sample) > 140) spokenSamples++;
                    double normalized = sample / 32768.0;
                    squares += normalized * normalized;
                }
                pcm.write(frame, 0, read * 2);
                double rms = Math.sqrt(squares / read);
                double db = 20 * Math.log10(Math.max(0.0001, rms));
                float target = (float) Math.min(1, Math.max(0, (db + 51) / 33));
                smoothLevel += (target - smoothLevel) * (target > smoothLevel ? .75f : .36f);
                float level = smoothLevel;
                int seconds = pcm.size() / (2 * RATE);
                ui.post(() -> { if (!cancelled) listener.level(level, seconds); });
            }
            if (recorder.getRecordingState() == AudioRecord.RECORDSTATE_RECORDING) recorder.stop();
            if (pcm.size() < RATE * .7 || spokenSamples < RATE / 10) {
                complete(null, "No speech was heard. Speak closer to the microphone and try again.");
            } else {
                complete(wav(pcm.toByteArray()), null);
            }
        } catch (IllegalArgumentException | IllegalStateException | SecurityException error) {
            complete(null, "Cannot record audio. Check microphone access and try again.");
        } finally {
            if (recorder != null) recorder.release();
        }
    }

    private void complete(byte[] wave, String error) {
        ui.post(() -> { if (!cancelled) listener.complete(wave, error); });
    }

    static byte[] wav(byte[] pcm) {
        ByteBuffer data = ByteBuffer.allocate(44 + pcm.length).order(ByteOrder.LITTLE_ENDIAN);
        data.put("RIFF".getBytes(StandardCharsets.US_ASCII)).putInt(36 + pcm.length);
        data.put("WAVEfmt ".getBytes(StandardCharsets.US_ASCII)).putInt(16);
        data.putShort((short) 1).putShort((short) 1).putInt(RATE).putInt(RATE * 2);
        data.putShort((short) 2).putShort((short) 16);
        data.put("data".getBytes(StandardCharsets.US_ASCII)).putInt(pcm.length).put(pcm);
        return data.array();
    }

    static int seconds(byte[] wav) { return Math.max(1, Math.round((wav.length - 44) / (2f * RATE))); }
}
