package dev.soletrando.android;

import android.Manifest;
import android.annotation.SuppressLint;
import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.InputMethod;
import android.app.KeyguardManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityEvent;
import android.view.inputmethod.EditorInfo;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.Locale;
import java.util.Objects;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;

import static dev.soletrando.android.Ui.dp;

public final class DictationService extends AccessibilityService {
    static final String HIDE_FLOATING_MIC = "dev.soletrando.android.hideFloatingMic";
    private enum State { READY, LISTENING, STOPPED, TRANSCRIBING, OFFLINE, ERROR }
    private static final int MIC_SCREEN_INSETS = WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout();
    private static final long DISABLE_MIC_HOLD_MS = 3_000;

    private final Handler ui = new Handler(Looper.getMainLooper());
    private final ExecutorService network = Executors.newSingleThreadExecutor();
    private final SharedPreferences.OnSharedPreferenceChangeListener settingsChanged = (storage, name) -> {
        if ("address".equals(name) || "port".equals(name) || Preferences.CLOUD_ENGINE.equals(name)
                || Preferences.FLOATING_MIC.equals(name)) {
            discard();
            render();
        } else if (Preferences.MIC_APPEARANCE.equals(name)) {
            updateMicAppearance();
        }
    };
    private final BroadcastReceiver screenChanged = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) {
            if (Intent.ACTION_SCREEN_OFF.equals(intent.getAction())) {
                discard();
                hideOverlay();
            } else {
                render();
            }
        }
    };

    private Preferences preferences;
    private WindowManager windows;
    private FrameLayout overlay;
    private Preferences.MicAppearance shownMic;
    private Ui.Wave waveform;
    private TextView listeningLabel;
    private EditorInfo editor;
    private State state = State.READY;
    private AudioCapture capture;
    private byte[] audio;
    private Future<?> request;
    private boolean confirmed;
    private int generation;
    private String error;

    @Override protected void onServiceConnected() {
        if (preferences == null) {
            preferences = new Preferences(this);
            windows = getSystemService(WindowManager.class);
            preferences.storage.registerOnSharedPreferenceChangeListener(settingsChanged);
            IntentFilter filter = new IntentFilter(Intent.ACTION_SCREEN_OFF);
            filter.addAction(Intent.ACTION_USER_PRESENT);
            registerReceiver(screenChanged, filter, Context.RECEIVER_NOT_EXPORTED);
        }
        render();
    }

    @Override public InputMethod onCreateInputMethod() {
        return new InputMethod(this) {
            @Override public void onStartInput(EditorInfo attribute, boolean restarting) {
                if (!restarting || !sameEditor(editor, attribute)) discard();
                editor = canDictate(attribute) ? attribute : null;
                render();
            }

            @Override public void onFinishInput() {
                editor = null;
                discard();
                hideOverlay();
            }
        };
    }

    @Override public void onAccessibilityEvent(AccessibilityEvent event) { }

    @Override public void onConfigurationChanged(Configuration configuration) {
        super.onConfigurationChanged(configuration);
        if (state == State.READY) render();
    }

    @Override public void onInterrupt() {
        discard();
        hideOverlay();
    }

    @Override public boolean onUnbind(Intent intent) {
        editor = null;
        discard();
        hideOverlay();
        if (preferences != null) {
            preferences.storage.unregisterOnSharedPreferenceChangeListener(settingsChanged);
            unregisterReceiver(screenChanged);
            preferences = null;
        }
        return super.onUnbind(intent);
    }

    @Override public void onDestroy() {
        discard();
        hideOverlay();
        network.shutdownNow();
        super.onDestroy();
    }

    private boolean canDictate(EditorInfo editor) {
        if (editor == null || (editor.inputType & InputType.TYPE_MASK_CLASS) != InputType.TYPE_CLASS_TEXT) {
            return false;
        }
        if (getPackageName().equals(editor.packageName) && HIDE_FLOATING_MIC.equals(editor.privateImeOptions)) {
            return false;
        }
        return switch (editor.inputType & InputType.TYPE_MASK_VARIATION) {
            case InputType.TYPE_TEXT_VARIATION_PASSWORD,
                    InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
                    InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
                    InputType.TYPE_TEXT_VARIATION_URI,
                    InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
                    InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS -> false;
            default -> true;
        };
    }

    private static boolean sameEditor(EditorInfo before, EditorInfo after) {
        return before != null && after != null && before.fieldId == after.fieldId
                && before.inputType == after.inputType && Objects.equals(before.packageName, after.packageName);
    }

    private boolean shouldShow() {
        return preferences != null && editor != null && preferences.endpoint() != null
                && preferences.floatingMic() && !getSystemService(KeyguardManager.class).isKeyguardLocked();
    }

    private void start() {
        if (!shouldShow()) {
            discard();
            return;
        }
        discard();
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            showError("Allow microphone access in Soletrando Settings.");
            return;
        }
        InputMethod input = getInputMethod();
        if (input == null || input.getCurrentInputConnection() == null) return;

        int session = generation;
        capture = new AudioCapture(ui, new AudioCapture.Listener() {
            @Override public void level(float level, int seconds) {
                if (session == generation && state == State.LISTENING && waveform != null) {
                    waveform.update(level);
                    String elapsed = String.format(Locale.ROOT, "Listening · %02d:%02d", seconds / 60, seconds % 60);
                    if (!elapsed.contentEquals(listeningLabel.getText())) listeningLabel.setText(elapsed);
                }
            }

            @Override public void complete(byte[] wav, String problem) {
                if (session != generation) return;
                capture = null;
                if (problem != null) {
                    showError(problem);
                } else {
                    audio = wav;
                    if (confirmed) transcribe();
                    else {
                        state = State.STOPPED;
                        render();
                    }
                }
            }
        });
        state = State.LISTENING;
        render();
        if (session == generation) capture.start();
    }

    private void confirm() {
        if (state == State.STOPPED) {
            transcribe();
        } else if (state == State.LISTENING && capture != null) {
            confirmed = true;
            state = State.TRANSCRIBING;
            capture.stop();
            render();
        }
    }

    private void transcribe() {
        EngineClient.Endpoint endpoint = preferences.endpoint();
        if (audio == null || endpoint == null || !shouldShow()) return;
        byte[] wav = audio;
        String language = preferences.language();
        int session = generation;
        state = State.TRANSCRIBING;
        render();
        if (session != generation) return;
        request = network.submit(() -> {
            try {
                String result = EngineClient.transcribe(endpoint, wav, language);
                ui.post(() -> insert(session, result));
            } catch (InterruptedException cancelled) {
                Thread.currentThread().interrupt();
            } catch (Exception failure) {
                ui.post(() -> {
                    if (session != generation) return;
                    if (failure instanceof EngineClient.Unavailable) {
                        error = failure.getMessage();
                        state = State.OFFLINE;
                        render();
                    } else {
                        showError(failure.getMessage());
                    }
                });
            }
        });
    }

    private void insert(int session, String text) {
        if (session != generation) return;
        var input = getInputMethod();
        var connection = input == null ? null : input.getCurrentInputConnection();
        if (connection == null || !shouldShow() || !sameEditor(editor, input.getCurrentInputEditorInfo())) {
            discard();
            hideOverlay();
            return;
        }
        connection.commitText(text, 1, null);
        if ((editor.imeOptions & EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING) == 0) {
            preferences.addTranscript(new Preferences.Entry(text, System.currentTimeMillis(),
                    AudioCapture.seconds(audio), preferences.language()));
        }
        cancelPanel();
    }

    private void showError(String message) {
        error = message == null || message.isBlank() ? "Dictation failed. Try again." : message;
        state = State.ERROR;
        render();
    }

    private void discard() {
        generation++;
        if (capture != null) capture.cancel();
        if (request != null) request.cancel(true);
        capture = null;
        request = null;
        audio = null;
        confirmed = false;
        error = null;
        state = State.READY;
    }

    private void cancelPanel() {
        discard();
        render();
    }

    private void hideOverlay() {
        FrameLayout window = overlay;
        overlay = null;
        shownMic = null;
        waveform = null;
        listeningLabel = null;
        // WindowManager registers the view before the first attachment callback.
        if (window != null) windows.removeViewImmediate(window);
    }

    private void render() {
        if (!shouldShow()) {
            hideOverlay();
            return;
        }
        waveform = null;
        listeningLabel = null;
        FrameLayout window = overlay == null ? new FrameLayout(this) : overlay;
        View content;
        int width;
        Preferences.MicAppearance appearance = null;
        if (state == State.READY) {
            appearance = preferences.micAppearance();
            Ui.Mic mic = Ui.floatingMic(this);
            mic.setContentDescription("Start voice dictation");
            mic.setOnClickListener(view -> start());
            content = mic;
            width = dp(this, appearance.size());
        } else {
            LinearLayout panel = Ui.row(this);
            panel.setBackground(Ui.rounded(this, Ui.SURFACE, 20, Ui.BORDER));
            int inset = dp(this, 8);
            panel.setPadding(inset, inset, inset, inset);
            TextView cancel = Ui.action(this, "×", false, this::cancelPanel);
            cancel.setTextSize(22);
            cancel.setContentDescription("Cancel dictation");
            panel.addView(cancel, dp(this, 48), dp(this, 48));
            LinearLayout body = Ui.column(this);
            body.setPadding(dp(this, 12), 0, dp(this, 12), 0);
            body.setGravity(Gravity.CENTER_VERTICAL);
            panel.addView(body, new LinearLayout.LayoutParams(0, -2, 1));
            switch (state) {
                case LISTENING -> {
                    listeningLabel = Ui.text(this, "Listening · 00:00", 12, Ui.TEXT, 400);
                    body.addView(listeningLabel);
                    waveform = new Ui.Wave(this);
                    body.addView(waveform, -1, dp(this, 24));
                    panel.addView(Ui.action(this, "OK", true, this::confirm), dp(this, 52), dp(this, 48));
                }
                case STOPPED -> {
                    body.addView(Ui.text(this, "Recording stopped", 13, Ui.TEXT, 600));
                    body.addView(Ui.text(this, "Tap OK to insert", 11, Ui.SUBTLE, 400));
                    panel.addView(Ui.action(this, "OK", true, this::confirm), dp(this, 52), dp(this, 48));
                }
                case TRANSCRIBING -> body.addView(Ui.text(this, "Transcribing…", 13, Ui.TEXT, 400));
                case OFFLINE -> {
                    body.addView(Ui.text(this, "Cannot reach the speech engine.", 12, Ui.AMBER, 400));
                    panel.addView(Ui.action(this, "Retry", true, this::transcribe), dp(this, 72), dp(this, 48));
                }
                case ERROR -> {
                    body.addView(Ui.text(this, error, 12, Ui.AMBER, 500));
                    boolean microphoneBlocked = checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                            != PackageManager.PERMISSION_GRANTED;
                    Runnable retry = microphoneBlocked ? this::openSettings : audio != null ? this::transcribe : this::start;
                    panel.addView(Ui.action(this, microphoneBlocked ? "Settings" : "Retry", true, retry));
                }
                default -> { }
            }
            content = panel;
            width = Math.min(dp(this, 344), windows.getCurrentWindowMetrics().getBounds().width() - dp(this, 48));
        }
        WindowManager.LayoutParams layout = new WindowManager.LayoutParams(width,
                appearance != null ? width : WindowManager.LayoutParams.WRAP_CONTENT,
                WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL,
                PixelFormat.TRANSLUCENT);
        layout.gravity = Gravity.END | Gravity.CENTER_VERTICAL;
        layout.x = dp(this, 24);
        if (appearance != null) placeMic(window, content, layout, appearance);
        layout.setTitle("Soletrando floating dictation");
        window.removeAllViews();
        window.addView(content, FrameLayout.LayoutParams.MATCH_PARENT, appearance != null
                ? FrameLayout.LayoutParams.MATCH_PARENT : FrameLayout.LayoutParams.WRAP_CONTENT);
        try {
            if (overlay == null) {
                windows.addView(window, layout);
                overlay = window;
            } else {
                windows.updateViewLayout(window, layout);
            }
            shownMic = appearance;
        } catch (WindowManager.BadTokenException disconnected) {
            // Android can revoke the overlay token before the service receives its unbind callback.
            discard();
            hideOverlay();
        }
    }

    private void updateMicAppearance() {
        if (state == State.READY && preferences != null && !preferences.micAppearance().equals(shownMic)) {
            render();
        }
    }

    private Rect micTravel(int diameter) {
        var metrics = windows.getCurrentWindowMetrics();
        Insets reserved = metrics.getWindowInsets().getInsetsIgnoringVisibility(MIC_SCREEN_INSETS);
        Rect bounds = metrics.getBounds();
        int xTravel = Math.max(0, bounds.width() - reserved.left - reserved.right - diameter);
        int yTravel = Math.max(0, bounds.height() - reserved.top - reserved.bottom - diameter);
        int xMargin = Math.min(dp(this, 24), xTravel / 2);
        int yMargin = Math.min(dp(this, 24), yTravel / 2);
        return new Rect(xMargin, yMargin, xTravel - xMargin, yTravel - yMargin);
    }

    @SuppressLint("RtlHardcoded") // Drag coordinates use the physical left of the display.
    private void placeMic(FrameLayout window, View mic, WindowManager.LayoutParams layout,
            Preferences.MicAppearance appearance) {
        Rect travel = micTravel(layout.width);
        layout.gravity = Gravity.TOP | Gravity.LEFT;
        layout.setFitInsetsTypes(MIC_SCREEN_INSETS);
        layout.setFitInsetsIgnoringVisibility(true);
        layout.softInputMode = WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING;
        layout.x = travel.left + Math.round(travel.width() * appearance.horizontal() / 100f);
        layout.y = travel.top + Math.round(travel.height() * appearance.vertical() / 100f);
        MicTouch touch = new MicTouch(window, mic, layout, travel, appearance);
        mic.setOnTouchListener(touch);
        mic.addOnAttachStateChangeListener(touch);
    }

    private final class MicTouch implements View.OnTouchListener, View.OnAttachStateChangeListener {
        private final FrameLayout window;
        private final View mic;
        private final WindowManager.LayoutParams layout;
        private final Rect travel;
        private final Preferences.MicAppearance appearance;
        private final int slop = ViewConfiguration.get(DictationService.this).getScaledTouchSlop();
        private final Runnable hold = this::finishHold;
        private final int[] trashLocation = new int[2];
        private float touchX;
        private float touchY;
        private int startX;
        private int startY;
        private boolean tracking;
        private boolean dragging;
        private View trash;

        MicTouch(FrameLayout window, View mic, WindowManager.LayoutParams layout, Rect travel,
                Preferences.MicAppearance appearance) {
            this.window = window;
            this.mic = mic;
            this.layout = layout;
            this.travel = travel;
            this.appearance = appearance;
        }

        private boolean isCurrent() {
            return overlay == window && mic.getParent() == window && mic.isAttachedToWindow();
        }

        private void finishHold() {
            if (!tracking || dragging || !isCurrent() || !shouldShow()) return;
            mic.setPressed(false);
            View target = Ui.floatingMicTrash(DictationService.this);
            int size = dp(DictationService.this, 60);
            WindowManager.LayoutParams targetLayout = new WindowManager.LayoutParams(size, size,
                    WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
                    WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE,
                    PixelFormat.TRANSLUCENT);
            targetLayout.gravity = Gravity.TOP | Gravity.CENTER_HORIZONTAL;
            targetLayout.setFitInsetsTypes(MIC_SCREEN_INSETS);
            targetLayout.setFitInsetsIgnoringVisibility(true);
            targetLayout.y = dp(DictationService.this, 12);
            targetLayout.setTitle("Soletrando floating mic trash");
            try {
                windows.addView(target, targetLayout);
            } catch (WindowManager.BadTokenException disconnected) {
                return;
            }
            trash = target;
            mic.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
        }

        private boolean overTrash(MotionEvent event) {
            if (trash == null || !trash.isAttachedToWindow()) return false;
            trash.getLocationOnScreen(trashLocation);
            float radius = trash.getWidth() / 2f;
            float dx = event.getRawX() - (trashLocation[0] + radius);
            float dy = event.getRawY() - (trashLocation[1] + radius);
            return dx * dx + dy * dy <= radius * radius;
        }

        private void cancelPress() {
            ui.removeCallbacks(hold);
            tracking = false;
            mic.setPressed(false);
            if (trash != null) {
                View target = trash;
                trash = null;
                windows.removeViewImmediate(target);
            }
        }

        private void savePosition() {
            int x = travel.width() == 0 ? appearance.horizontal()
                    : Math.round(100f * (layout.x - travel.left) / travel.width());
            int y = travel.height() == 0 ? appearance.vertical()
                    : Math.round(100f * (layout.y - travel.top) / travel.height());
            shownMic = new Preferences.MicAppearance(x, y, appearance.size());
            preferences.saveMicAppearance(shownMic);
        }

        @Override public boolean onTouch(View view, MotionEvent event) {
            if (!isCurrent()) return false;
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_DOWN -> {
                    touchX = event.getRawX();
                    touchY = event.getRawY();
                    startX = layout.x;
                    startY = layout.y;
                    tracking = true;
                    dragging = false;
                    mic.setPressed(true);
                    ui.postDelayed(hold, DISABLE_MIC_HOLD_MS);
                }
                case MotionEvent.ACTION_MOVE -> {
                    if (!tracking) return true;
                    float dx = event.getRawX() - touchX;
                    float dy = event.getRawY() - touchY;
                    if (!dragging && Math.hypot(dx, dy) <= slop) return true;
                    dragging = true;
                    ui.removeCallbacks(hold);
                    mic.setPressed(false);
                    layout.x = Math.max(travel.left, Math.min(travel.right, startX + Math.round(dx)));
                    layout.y = Math.max(travel.top, Math.min(travel.bottom, startY + Math.round(dy)));
                    windows.updateViewLayout(window, layout);
                    if (trash != null) trash.setActivated(overTrash(event));
                }
                case MotionEvent.ACTION_UP -> {
                    boolean wasTracking = tracking;
                    boolean drop = dragging && overTrash(event);
                    boolean tap = trash == null && event.getEventTime() - event.getDownTime() < DISABLE_MIC_HOLD_MS;
                    cancelPress();
                    if (wasTracking) {
                        if (drop) preferences.storage.edit().putBoolean(Preferences.FLOATING_MIC, false).apply();
                        else if (dragging) savePosition();
                        else if (tap) mic.performClick();
                    }
                    dragging = false;
                }
                case MotionEvent.ACTION_CANCEL, MotionEvent.ACTION_POINTER_DOWN -> {
                    cancelPress();
                    if (dragging) {
                        dragging = false;
                        layout.x = startX;
                        layout.y = startY;
                        windows.updateViewLayout(window, layout);
                    }
                }
                default -> { }
            }
            return true;
        }

        @Override public void onViewAttachedToWindow(View view) { }

        @Override public void onViewDetachedFromWindow(View view) {
            cancelPress();
        }
    }

    private void openSettings() {
        startActivity(new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }
}
