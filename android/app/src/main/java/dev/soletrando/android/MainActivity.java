package dev.soletrando.android;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.Dialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.util.TypedValue;
import android.window.OnBackInvokedDispatcher;
import android.widget.FrameLayout;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;

import java.text.DateFormat;
import java.time.Instant;
import java.time.LocalDate;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;

import static dev.soletrando.android.Ui.add;
import static dev.soletrando.android.Ui.dp;
import static dev.soletrando.android.Ui.space;
import static dev.soletrando.android.Ui.Glyph.Kind.*;

public final class MainActivity extends Activity {
    private enum Page { WELCOME, CONNECT, MICROPHONE, VOICE, FLOATING_MIC, DICTATE, PRACTICE,
        RECORDING, REVIEW, RESTORE, HISTORY, SETTINGS, MODEL }
    private static final int MICROPHONE_REQUEST = 1;

    private final ExecutorService network = Executors.newSingleThreadExecutor();
    private Preferences preferences;
    private Page page;
    private Future<?> connectionCheck;
    private boolean checking;
    private Boolean engineOnline;
    private boolean micPreviouslyGranted;
    private boolean servicePreviouslyEnabled;
    private int checkGeneration;
    private String addressDraft;
    private String portDraft;
    private String connectionError = "";
    private String practiceDraft = "";
    private final Handler ui = new Handler(Looper.getMainLooper());
    private AudioCapture capture;
    private Future<?> voiceRequest;
    private int voiceGeneration;
    private boolean confirmedRecording;
    private boolean transcribing;
    private boolean detecting;
    private String detectedLanguage;
    private byte[] pendingAudio;
    private String recordingError = "";
    private int elapsed;
    private Ui.Wave captureWave;
    private TextView captureClock;
    private Preferences.Entry transcript;
    private String reviewDraft = "";
    private TextView copiedNotice;

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        preferences = new Preferences(this);
        EngineClient.Endpoint endpoint = preferences.endpoint();
        addressDraft = endpoint == null ? "" : endpoint.address();
        portDraft = endpoint == null ? "49134" : Integer.toString(endpoint.port());
        page = nextSetupPage();
        if (saved != null) {
            Page previous = Page.valueOf(saved.getString("page", page.name()));
            if (previous != Page.RECORDING && previous != Page.REVIEW && previous != Page.RESTORE) page = previous;
            addressDraft = saved.getString("address", addressDraft);
            portDraft = saved.getString("port", portDraft);
            practiceDraft = saved.getString("practice", "");
        }
        micPreviouslyGranted = microphoneGranted();
        servicePreviouslyEnabled = Preferences.serviceEnabled(this);
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::goBack);
        render();
        if (page == Page.DICTATE || page == Page.MODEL) verifySavedEngine();
    }

    @Override protected void onResume() {
        super.onResume();
        if (preferences == null) return;
        boolean microphone = microphoneGranted();
        boolean service = Preferences.serviceEnabled(this);
        if (micPreviouslyGranted != microphone || servicePreviouslyEnabled != service) {
            micPreviouslyGranted = microphone;
            servicePreviouslyEnabled = service;
            if (page == Page.MICROPHONE || page == Page.FLOATING_MIC) page = nextSetupPage();
            render();
        }
    }

    @Override protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        out.putString("page", page.name());
        out.putString("address", addressDraft);
        out.putString("port", portDraft);
        out.putString("practice", practiceDraft);
    }

    @Override protected void onDestroy() {
        cancelCheck();
        cancelVoiceWork();
        persistReview();
        network.shutdownNow();
        super.onDestroy();
    }

    @Override protected void onStop() {
        super.onStop();
        if (capture != null && !confirmedRecording) {
            cancelVoiceWork();
            if (page == Page.RECORDING) page = Page.DICTATE;
            render();
        }
        persistReview();
    }

    @Override public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(requestCode, permissions, results);
        if (requestCode == MICROPHONE_REQUEST) {
            micPreviouslyGranted = microphoneGranted();
            if (page == Page.MICROPHONE && micPreviouslyGranted) page = nextSetupPage();
            render();
        }
    }

    private boolean microphoneGranted() {
        return checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
    }

    private Page nextSetupPage() {
        if (preferences.endpoint() == null) return Page.WELCOME;
        if (!preferences.modelInstalled()) return Page.MODEL;
        if (!microphoneGranted()) return Page.MICROPHONE;
        if (preferences.needsVoiceSetup()) return Page.VOICE;
        if (!Preferences.serviceEnabled(this)) return Page.FLOATING_MIC;
        return Page.DICTATE;
    }

    private void show(Page next) {
        cancelCheck();
        if (capture != null || detecting || transcribing) cancelVoiceWork();
        persistReview();
        var insets = getWindow().getInsetsController();
        if (insets != null) insets.hide(WindowInsets.Type.ime());
        page = next;
        connectionError = "";
        render();
    }

    private void goBack() {
        switch (page) {
            case CONNECT -> show(preferences.endpoint() == null ? Page.WELCOME
                    : pendingAudio == null ? Page.SETTINGS : Page.RESTORE);
            case MODEL -> show(Page.SETTINGS);
            case HISTORY, SETTINGS, PRACTICE, REVIEW, RESTORE -> show(Page.DICTATE);
            case RECORDING -> {
                pendingAudio = null;
                show(Page.DICTATE);
            }
            default -> finish();
        }
    }

    private void render() {
        captureWave = null;
        captureClock = null;
        copiedNotice = null;
        LinearLayout root = Ui.column(this);
        root.setBackgroundColor(Ui.CANVAS);
        root.setOnApplyWindowInsetsListener((view, supplied) -> {
            Insets system = supplied.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            Insets keyboard = supplied.getInsets(WindowInsets.Type.ime());
            view.setPadding(system.left, Math.max(system.top, dp(this, 56)), system.right,
                    Math.max(Math.max(system.bottom, dp(this, 34)), keyboard.bottom));
            return supplied;
        });

        int margin = dp(this, 24 + Math.max(0, getResources().getConfiguration().screenWidthDp - 500) / 2);
        boolean hasTabs = selectedTab() != null;
        root.addView(header(margin, hasTabs), -1, dp(this, 48));
        FrameLayout stage = new FrameLayout(this);
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setClipToPadding(false);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout body = Ui.column(this);
        body.setPadding(margin, 0, margin, 0);
        body.setFocusableInTouchMode(true);
        scroll.addView(body, -1, -2);
        stage.addView(scroll, -1, -1);
        root.addView(stage, new LinearLayout.LayoutParams(-1, 0, 1));

        switch (page) {
            case WELCOME -> welcomeScreen(body);
            case CONNECT -> connectScreen(body);
            case MICROPHONE -> microphoneScreen(body);
            case VOICE -> voiceScreen(body);
            case FLOATING_MIC -> floatingScreen(body);
            case DICTATE -> dictateScreen(body);
            case PRACTICE -> practiceScreen(body);
            case RECORDING -> recordingScreen(body);
            case REVIEW -> reviewScreen(body, stage);
            case HISTORY -> historyScreen(body);
            case SETTINGS -> settingsScreen(body);
            case MODEL -> modelScreen(body);
            case RESTORE -> restoreScreen(body);
        }
        if (page == Page.DICTATE || page == Page.HISTORY) {
            int diameter = dp(this, 56);
            Ui.Mic mic = Ui.floatingMic(this);
            mic.setContentDescription("Record in Soletrando");
            mic.setFocusable(true);
            mic.setOnClickListener(view -> startRecording(false));
            FrameLayout.LayoutParams layout = new FrameLayout.LayoutParams(diameter, diameter, Gravity.BOTTOM | Gravity.END);
            layout.setMarginEnd(margin);
            layout.bottomMargin = dp(this, 16);
            stage.addView(mic, layout);
        }
        if (hasTabs) root.addView(navigation(), -1, dp(this, 72));
        setContentView(root);
        body.requestFocus();
    }

    private Page selectedTab() {
        return switch (page) {
            case DICTATE, PRACTICE, RECORDING, REVIEW, RESTORE -> Page.DICTATE;
            case HISTORY -> Page.HISTORY;
            case SETTINGS, MODEL -> Page.SETTINGS;
            default -> null;
        };
    }

    private LinearLayout header(int margin, boolean settings) {
        LinearLayout header = Ui.row(this);
        header.setPadding(margin, 0, margin, 0);
        FrameLayout mark = new FrameLayout(this);
        mark.setBackground(Ui.rounded(this, Ui.TEXT, 9, 0));
        Ui.Mic icon = new Ui.Mic(this, Ui.INK);
        icon.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        mark.addView(icon, new FrameLayout.LayoutParams(dp(this, 15), dp(this, 15), Gravity.CENTER));
        header.addView(mark, dp(this, 30), dp(this, 30));
        TextView brand = Ui.designText(this, "Soletrando", 14, Ui.TEXT, 500, 1.45f);
        brand.setPadding(dp(this, 10), 0, 0, 0);
        header.addView(brand, new LinearLayout.LayoutParams(0, -2, 1));
        if (settings) {
            header.addView(Ui.iconButton(this, SETTINGS, "Open settings", () -> show(Page.SETTINGS)),
                    dp(this, 48), dp(this, 48));
        }
        return header;
    }

    private LinearLayout navigation() {
        LinearLayout nav = Ui.row(this);
        nav.setBackground(Ui.rounded(this, Ui.SURFACE, 0, Ui.BORDER));
        navigationItem(nav, Page.DICTATE, "Dictate", null);
        navigationItem(nav, Page.HISTORY, "History", HISTORY);
        navigationItem(nav, Page.SETTINGS, "Settings", SETTINGS);
        return nav;
    }

    private void navigationItem(LinearLayout nav, Page target, String label, Ui.Glyph.Kind icon) {
        boolean selected = selectedTab() == target;
        int color = selected ? Ui.TEXT : Ui.SUBTLE;
        LinearLayout tab = Ui.column(this);
        tab.setGravity(Gravity.CENTER);
        tab.setContentDescription(label);
        tab.setSelected(selected);
        tab.setFocusable(true);
        Ui.buttonBackground(tab, android.graphics.Color.TRANSPARENT, 0, 0);
        tab.setOnClickListener(view -> show(target));
        View glyph = icon == null ? new Ui.Mic(this, color) : new Ui.Glyph(this, icon, color);
        int diameter = dp(this, 20);
        tab.addView(glyph, diameter, diameter);
        TextView name = Ui.text(this, label, 12, color, 400);
        name.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        LinearLayout.LayoutParams text = new LinearLayout.LayoutParams(-2, -2);
        text.topMargin = dp(this, 3);
        tab.addView(name, text);
        nav.addView(tab, new LinearLayout.LayoutParams(0, -1, 1));
    }

    private TextView line(String label, int size, int color, int weight, float leading, int height) {
        TextView view = Ui.designText(this, label, size, color, weight, leading);
        view.setMinHeight(dp(this, height));
        return view;
    }

    private TextView centered(String label, int size, int color, int weight, int height) {
        TextView view = line(label, size, color, weight, 1.45f, height);
        view.setGravity(Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        return view;
    }

    private void intro(LinearLayout body, String step, String title, String description) {
        TextView caption = Ui.caption(this, step);
        caption.setMinHeight(dp(this, 20));
        add(body, caption, 19);
        add(body, line(title, 28, Ui.TEXT, 600, 1.3f, 80), 12);
        add(body, line(description, 14, Ui.MUTED, 400, 1.45f, 70), 6);
    }

    private void stretch(LinearLayout body, int min) {
        View gap = new View(this);
        gap.setMinimumHeight(dp(this, min));
        body.addView(gap, new LinearLayout.LayoutParams(1, dp(this, min), 1));
    }

    private void welcomeScreen(LinearLayout body) {
        intro(body, "WELCOME", "Your voice,\non every screen.",
                "Connect your phone to the computer that runs the iii engine and Voice Worker.");
        LinearLayout illustration = Ui.card(this, Ui.SURFACE, 20);
        illustration.setMinimumHeight(dp(this, 172));
        LinearLayout devices = Ui.row(this);
        device(devices, PHONE, "This phone");
        devices.addView(new Ui.Glyph(this, ARROW, Ui.SUBTLE), dp(this, 22), dp(this, 22));
        device(devices, ENGINE, "Your engine");
        illustration.addView(devices, -1, -2);
        add(illustration, centered("Speak here. Your computer transcribes.", 12, Ui.MUTED, 400, 24), 18);
        add(body, illustration, 24);
        stretch(body, 24);
        add(body, Ui.action(this, "Connect by address", true, () -> show(Page.CONNECT)), 0);
        add(body, centered("Need an engine?\nSet up Soletrando on a computer first.", 12, Ui.MUTED, 400, 55), 21);
        space(body, 64);
    }

    private void device(LinearLayout row, Ui.Glyph.Kind kind, String name) {
        LinearLayout item = Ui.column(this);
        item.setGravity(Gravity.CENTER_HORIZONTAL);
        item.addView(new Ui.Glyph(this, kind, Ui.MUTED), dp(this, 32), dp(this, 32));
        add(item, centered(name, 13, Ui.TEXT, 500, 25), 12);
        row.addView(item, new LinearLayout.LayoutParams(0, -2, 1));
    }

    private void connectScreen(LinearLayout body) {
        intro(body, "CONNECT ENGINE", "Connect your\nengine", "Enter the address and port of an iii engine running Voice.");
        add(body, line("Address", 13, Ui.TEXT, 500, 1.45f, 22), 18);
        EditText address = field("Address", "Computer name or IP address", addressDraft,
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI, draft -> addressDraft = draft);
        address.setTextSize(13);
        add(body, address, 10);
        add(body, line("Port", 13, Ui.TEXT, 500, 1.45f, 22), 26);
        EditText port = field("Port", "49134", portDraft, InputType.TYPE_CLASS_NUMBER, draft -> portDraft = draft);
        port.setTextSize(18);
        port.setTypeface(Ui.type(this, 500));
        add(body, port, 10);
        address.setEnabled(!checking);
        port.setEnabled(!checking);
        LinearLayout explanation = Ui.card(this, Ui.SELECTED, 16);
        explanation.setMinimumHeight(dp(this, 108));
        LinearLayout heading = Ui.row(this);
        heading.addView(new Ui.Glyph(this, ENGINE, Ui.MUTED), dp(this, 28), dp(this, 28));
        TextView title = line("Speech engine", 17, Ui.TEXT, 600, 1.45f, 24);
        title.setPadding(dp(this, 15), 0, 0, 0);
        heading.addView(title);
        explanation.addView(heading);
        add(explanation, line("Your audio is processed on the connected computer.", 12, Ui.MUTED, 400, 1.45f, 24), 8);
        add(body, explanation, 24);
        if (!connectionError.isEmpty()) add(body, line(connectionError, 13, Ui.AMBER, 500, 1.45f, 24), 12);
        stretch(body, 24);
        TextView check = Ui.action(this, checking ? "Checking connection…" : "Check connection", true, this::connect);
        check.setEnabled(!checking);
        add(body, check, 0);
        add(body, Ui.textAction(this, "Back", () -> show(preferences.endpoint() == null ? Page.WELCOME
                : pendingAudio == null ? Page.SETTINGS : Page.RESTORE)), 12);
    }

    private void microphoneScreen(LinearLayout body) {
        intro(body, "STEP 1 OF 2", "Let's set up\nyour microphone", "Allow microphone access to record your voice on this phone.");
        LinearLayout explanation = Ui.card(this, Ui.SURFACE, 23);
        explanation.setMinimumHeight(dp(this, 235));
        FrameLayout mark = new FrameLayout(this);
        mark.setBackground(Ui.rounded(this, Ui.RAISED, 36, 0));
        Ui.Mic mic = new Ui.Mic(this, Ui.MUTED);
        mark.addView(mic, new FrameLayout.LayoutParams(dp(this, 34), dp(this, 34), Gravity.CENTER));
        LinearLayout.LayoutParams markPosition = new LinearLayout.LayoutParams(dp(this, 72), dp(this, 72));
        markPosition.gravity = Gravity.CENTER_HORIZONTAL;
        explanation.addView(mark, markPosition);
        add(explanation, centered("The microphone is on only\nwhen you start a recording.", 16, Ui.TEXT, 500, 51), 25);
        add(explanation, centered("Processed on the " + engineName() + " engine", 12, Ui.MUTED, 400, 24), 20);
        add(body, explanation, 22);
        stretch(body, 24);
        add(body, Ui.action(this, "Allow microphone", true, this::askMicrophone), 0);
        TextView permissions = centered("If access is blocked, allow the microphone\nin your system settings.", 12, Ui.MUTED, 400, 58);
        permissions.setOnClickListener(view -> openAppPermissions());
        add(body, permissions, 16);
        space(body, 37);
    }

    private LinearLayout infoCard(String heading, String text, int height) {
        LinearLayout card = Ui.card(this, Ui.SURFACE, 19);
        card.setMinimumHeight(dp(this, height));
        add(card, line(heading, 17, Ui.TEXT, 600, 1.45f, 25), 0);
        add(card, line(text, 13, Ui.MUTED, 400, 1.45f, 20), 13);
        return card;
    }

    private void floatingScreen(LinearLayout body) {
        intro(body, "VOICE INPUT", "Type with\nyour voice", "Use the floating mic next to editable text with your usual keyboard.");
        add(body, infoCard("Enable Soletrando", "In Accessibility, open installed apps and enable Soletrando floating mic.", 114), 24);
        add(body, infoCard("Confirm before inserting", "Tap the mic, speak, then tap OK to send the recording to your engine.", 128), 18);
        stretch(body, 24);
        add(body, Ui.action(this, "Enable floating mic", true, this::openAccessibility), 0);
        TextView next = centered("Then return here to try voice typing.", 13, Ui.MUTED, 400, 48);
        next.setOnClickListener(view -> show(Page.DICTATE));
        add(body, next, 19);
        space(body, 44);
    }

    private String engineName() {
        EngineClient.Endpoint endpoint = preferences.endpoint();
        return endpoint == null ? "connected computer" : endpoint.address().replaceFirst("^wss?://", "");
    }

    private LinearLayout engineCard(int height) {
        boolean offline = Boolean.FALSE.equals(engineOnline);
        String title = offline ? engineName() + " is offline" : engineName();
        String subtitle = offline ? "Could not reach the speech engine" : "Transcription on your computer";
        return settingRow(offline ? WIFI : ENGINE, title, subtitle, height,
                offline ? Ui.AMBER : Ui.MUTED, false, Boolean.TRUE.equals(engineOnline), null);
    }

    private void dictateScreen(LinearLayout body) {
        add(body, engineCard(70), 14);
        add(body, line("What will you\nwrite today?", 30, Ui.TEXT, 600, 1.3f, 94), 36);
        add(body, line(languageName(preferences.language()) + " · " + preferences.modelName(),
                13, Ui.MUTED, 400, 1.45f, 28), 11);
        add(body, centered("Ready when you are", 16, Ui.TEXT, 500, 28), 70);
        String tip = recordingError.isEmpty() ? "Use the floating mic to dictate." : recordingError;
        add(body, centered(tip, 12, recordingError.isEmpty() ? Ui.MUTED : Ui.AMBER, 400, 26), 14);
        List<Preferences.Entry> saved = preferences.history();
        if (saved.isEmpty()) {
            add(body, settingRow(HISTORY, null, "Your first dictation will appear here.", 76,
                    Ui.SUBTLE, false, false, null), 57);
        } else {
            Preferences.Entry latest = saved.get(0);
            add(body, settingRow(HISTORY, null, latest.text(), 76, Ui.SUBTLE, false, false,
                    () -> openReview(latest)), 57);
        }
        TextView keyboard = Ui.textAction(this, "Set up voice typing", () -> show(
                Preferences.serviceEnabled(this) && microphoneGranted() ? Page.PRACTICE : nextSetupPage()));
        keyboard.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        keyboard.setPadding(0, 0, 0, 0);
        keyboard.setTextColor(Ui.MUTED);
        keyboard.setTextSize(13);
        add(body, keyboard, 0);
        space(body, 72);
    }

    private void practiceScreen(LinearLayout body) {
        add(body, engineCard(70), 14);
        add(body, line("Try voice typing", 28, Ui.TEXT, 600, 1.3f, 46), 36);
        add(body, line("Focus the field, tap the floating mic, then tap OK.", 14, Ui.MUTED, 400, 1.45f, 44), 12);
        EditText input = field("Practice field", "Write something here", practiceDraft,
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                        | InputType.TYPE_TEXT_FLAG_MULTI_LINE, draft -> practiceDraft = draft);
        input.setMinLines(4);
        add(body, input, 16);
        if (!preferences.floatingMic()) {
            add(body, Ui.textAction(this, "Enable floating mic in Settings", () -> show(Page.SETTINGS)), 12);
        }
    }

    private LinearLayout settingRow(Ui.Glyph.Kind icon, String heading, String text, int height, int iconColor,
            boolean chevron, boolean statusDot, Runnable run) {
        LinearLayout row = Ui.row(this);
        row.setMinimumHeight(dp(this, height));
        int inset = dp(this, 16);
        row.setPadding(inset, dp(this, 10), inset, dp(this, 10));
        Ui.buttonBackground(row, Ui.SURFACE, 12, Ui.BORDER);
        View glyph = icon == null ? new Ui.Mic(this, iconColor) : new Ui.Glyph(this, icon, iconColor);
        row.addView(glyph, dp(this, 24), dp(this, 24));
        LinearLayout copy = Ui.column(this);
        copy.setPadding(dp(this, 16), 0, dp(this, 12), 0);
        if (heading != null) add(copy, line(heading, 14, Ui.TEXT, 500, 1.45f, 20), 0);
        TextView detail = line(text, 12, Ui.MUTED, 400, 1.45f, 18);
        detail.setMaxLines(2);
        add(copy, detail, heading == null ? 0 : 4);
        row.addView(copy, new LinearLayout.LayoutParams(0, -2, 1));
        if (chevron) row.addView(new Ui.Glyph(this, CHEVRON, Ui.SUBTLE), dp(this, 16), dp(this, 16));
        if (statusDot) {
            View dot = new View(this);
            dot.setBackground(Ui.rounded(this, Ui.GREEN, 3, 0));
            row.addView(dot, dp(this, 6), dp(this, 6));
        }
        if (run != null) {
            row.setFocusable(true);
            row.setOnClickListener(view -> run.run());
        }
        return row;
    }

    private void settingsScreen(LinearLayout body) {
        add(body, line("Settings", 30, Ui.TEXT, 600, 1.3f, 48), 27);
        add(body, engineCard(72), 5);
        if (!connectionError.isEmpty()) add(body, line(connectionError, 12, Ui.AMBER, 500, 1.45f, 22), 8);
        add(body, settingRow(GLOBE, "Speech language", languageName(preferences.language()), 72,
                Ui.MUTED, true, false, this::chooseLanguage), 16);
        add(body, settingRow(null, "Microphone", microphoneGranted() ? "This device microphone" : "Allow microphone access",
                72, Ui.MUTED, true, false, microphoneGranted() ? this::openAppPermissions : this::askMicrophone), 16);
        add(body, settingRow(ENGINE, "Engine model", preferences.modelName() + " · " + engineName(), 72,
                Ui.MUTED, true, false, () -> show(Page.MODEL)), 16);
        add(body, settingSwitch("Save history on this device", "Review and copy your text later.",
                "history_enabled", preferences.historyEnabled(), null), 16);
        add(body, settingSwitch("Floating mic", "Show next to editable text.", "floating_mic", preferences.floatingMic(),
                this::chooseMicAppearance), 16);
        add(body, Ui.textAction(this, "Change engine", () -> show(Page.CONNECT)), 8);
        space(body, 18);
    }

    private LinearLayout settingSwitch(String heading, String text, String key, boolean checked, Runnable edit) {
        LinearLayout row = Ui.row(this);
        row.setMinimumHeight(dp(this, 80));
        int inset = dp(this, 16);
        row.setPadding(inset, dp(this, 10), inset, dp(this, 10));
        Ui.buttonBackground(row, Ui.SURFACE, 12, Ui.BORDER);
        LinearLayout copy = Ui.column(this);
        add(copy, line(heading, 13, Ui.TEXT, 500, 1.45f, 23), 0);
        add(copy, line(text, 11, Ui.MUTED, 400, 1.45f, 19), 9);
        if (edit != null) {
            copy.setContentDescription("Position and size");
            copy.setFocusable(true);
            copy.setOnClickListener(view -> edit.run());
        }
        row.addView(copy, new LinearLayout.LayoutParams(0, -2, 1));
        Ui.Toggle toggle = new Ui.Toggle(this);
        toggle.setContentDescription(heading);
        toggle.setChecked(checked);
        toggle.setTranslationY(dp(this, -6));
        toggle.setOnCheckedChangeListener((button, enabled) -> preferences.storage.edit().putBoolean(key, enabled).apply());
        row.addView(toggle, dp(this, 48), dp(this, 48));
        return row;
    }

    private void chooseMicAppearance() {
        Preferences.MicAppearance saved = preferences.micAppearance();
        LinearLayout controls = Ui.column(this);
        int inset = dp(this, 24);
        controls.setPadding(inset, dp(this, 12), inset, dp(this, 12));
        FrameLayout preview = new FrameLayout(this);
        preview.setBackground(Ui.rounded(this, Ui.CANVAS, 12, Ui.BORDER));
        preview.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        Ui.Mic mic = Ui.floatingMic(this);
        preview.addView(mic, new FrameLayout.LayoutParams(0, 0));
        controls.addView(preview, -1, dp(this, 152));

        SeekBar horizontal = micSlider(controls, "Horizontal position", 0, 100, saved.horizontal());
        SeekBar vertical = micSlider(controls, "Vertical position", 0, 100, saved.vertical());
        SeekBar size = micSlider(controls, "Size", Preferences.MicAppearance.MIN_SIZE,
                Preferences.MicAppearance.MAX_SIZE, saved.size());
        Runnable updatePreview = () -> {
            int diameter = dp(this, size.getProgress() * .7f);
            if (mic.getLayoutParams().width != diameter) {
                mic.setLayoutParams(new FrameLayout.LayoutParams(diameter, diameter));
            }
            int margin = dp(this, 10);
            mic.setTranslationX(margin + Math.max(0, preview.getWidth() - diameter - 2 * margin)
                    * horizontal.getProgress() / 100f);
            mic.setTranslationY(margin + Math.max(0, preview.getHeight() - diameter - 2 * margin)
                    * vertical.getProgress() / 100f);
        };
        SeekBar.OnSeekBarChangeListener update = new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar slider, int progress, boolean fromUser) { updatePreview.run(); }
            @Override public void onStartTrackingTouch(SeekBar slider) { }
            @Override public void onStopTrackingTouch(SeekBar slider) { }
        };
        horizontal.setOnSeekBarChangeListener(update);
        vertical.setOnSeekBarChangeListener(update);
        size.setOnSeekBarChangeListener(update);
        preview.addOnLayoutChangeListener((view, left, top, right, bottom, oldLeft, oldTop, oldRight, oldBottom) ->
                updatePreview.run());
        add(controls, Ui.action(this, "Reset to default", false, () -> {
            var defaults = Preferences.MicAppearance.DEFAULT;
            horizontal.setProgress(defaults.horizontal());
            vertical.setProgress(defaults.vertical());
            size.setProgress(defaults.size());
        }), 8);
        add(controls, Ui.textAction(this, "Accessibility settings", this::openAccessibility), 0);
        ScrollView scroll = new ScrollView(this);
        scroll.addView(controls);
        new AlertDialog.Builder(this).setTitle("Position and size").setView(scroll)
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Save", (dialog, button) -> preferences.saveMicAppearance(
                        new Preferences.MicAppearance(horizontal.getProgress(), vertical.getProgress(), size.getProgress())))
                .show();
    }

    private SeekBar micSlider(LinearLayout body, String label, int min, int max, int value) {
        add(body, Ui.text(this, label, 13, Ui.TEXT, 600), 12);
        SeekBar slider = new SeekBar(this);
        slider.setContentDescription(label);
        slider.setMin(min);
        slider.setMax(max);
        slider.setProgress(value);
        slider.setMinimumHeight(dp(this, 40));
        slider.setThumbTintList(ColorStateList.valueOf(Ui.TEXT));
        slider.setProgressTintList(ColorStateList.valueOf(Ui.GREEN));
        body.addView(slider, -1, -2);
        return slider;
    }

    private void chooseLanguage() {
        List<String> choices = preferences.languages();
        String[] labels = choices.stream().map(MainActivity::languageName).toArray(String[]::new);
        new AlertDialog.Builder(this).setTitle("Speech language")
                .setSingleChoiceItems(labels, choices.indexOf(preferences.language()), (dialog, index) -> {
                    dialog.dismiss();
                    if (page == Page.VOICE) confirmLanguage(choices.get(index));
                    else {
                        preferences.storage.edit().putString("language", choices.get(index)).apply();
                        render();
                    }
                }).setNegativeButton("Cancel", null).show();
    }

    private static String languageName(String code) {
        return "auto".equals(code) ? "Automatic language" : Locale.forLanguageTag(code).getDisplayLanguage(Locale.ENGLISH);
    }

    private void voiceScreen(LinearLayout body) {
        intro(body, "STEP 2 OF 2", "Say a sentence\nto test your voice", "Say: “Today I will use my voice to write.”");
        LinearLayout sample = Ui.card(this, Ui.SURFACE, 16);
        sample.setMinimumHeight(dp(this, 132));
        captureWave = new Ui.Wave(this, Ui.MUTED, true);
        LinearLayout.LayoutParams wave = new LinearLayout.LayoutParams(-1, dp(this, 56));
        wave.setMargins(dp(this, 24), 0, dp(this, 24), 0);
        sample.addView(captureWave, wave);
        if (detectedLanguage != null) {
            captureWave.freeze();
            add(sample, statusPill("Voice detected", Ui.GREEN, 144), 12);
        } else {
            if (pendingAudio != null) captureWave.freeze();
            add(sample, statusPill(detecting ? "Detecting language…" : capture != null ? "Listening"
                    : pendingAudio != null ? "Sample ready" : "Voice sample", Ui.MUTED, 144), 12);
        }
        add(body, sample, 9);
        if (detectedLanguage != null) {
            LinearLayout language = settingRow(GLOBE, languageName(detectedLanguage), "Detected from your voice sample", 88,
                    Ui.MUTED, false, false, null);
            language.setBackground(Ui.rounded(this, Ui.SELECTED, 12, Ui.BORDER));
            add(body, language, 16);
        }
        add(body, settingRow(CHECK, preferences.modelName() + " · Ready",
                "Installed on the " + engineName() + " computer", 70, Ui.GREEN, false, false, null), 16);
        if (!recordingError.isEmpty()) add(body, line(recordingError, 13, Ui.AMBER, 500, 1.45f, 24), 12);
        stretch(body, 24);
        String label = detecting ? "Detecting language…" : capture != null || pendingAudio != null ? "Finish voice test"
                : detectedLanguage != null ? "Confirm and continue" : "Test microphone";
        TextView action = Ui.action(this, label, true, () -> {
            if (capture != null || pendingAudio != null) finishRecording();
            else if (detectedLanguage != null) confirmLanguage(detectedLanguage);
            else startRecording(true);
        });
        action.setEnabled(!detecting && !confirmedRecording);
        add(body, action, 0);
        add(body, Ui.textAction(this, "Choose another language", this::chooseLanguage), 12);
    }

    private LinearLayout statusPill(String label, int color, int width) {
        LinearLayout aligned = Ui.row(this);
        aligned.setGravity(Gravity.CENTER);
        TextView pill = centered("•  " + label, 12, color, 400, 28);
        pill.setGravity(Gravity.CENTER);
        pill.setBackground(Ui.rounded(this, Ui.RAISED, 7, 0));
        aligned.addView(pill, dp(this, width), -2);
        return aligned;
    }

    private void confirmLanguage(String language) {
        preferences.storage.edit().putString("language", language).putBoolean("voice_setup_pending", false).apply();
        show(nextSetupPage());
    }

    private void recordingScreen(LinearLayout body) {
        add(body, engineCard(70), 14);
        add(body, statusPill(capture != null && !confirmedRecording ? "Microphone on" : "Microphone off",
                capture != null && !confirmedRecording ? Ui.RED : Ui.MUTED, 160), 32);
        add(body, centered(transcribing ? "Transcribing…" : capture != null ? "Listening." : "Recording complete",
                30, Ui.TEXT, 600, 52), 20);
        captureClock = centered(clock(elapsed), 38, Ui.TEXT, 500, 54);
        add(body, captureClock, 8);
        captureWave = new Ui.Wave(this, Ui.RED, true);
        LinearLayout.LayoutParams wave = new LinearLayout.LayoutParams(-1, dp(this, 56));
        wave.setMargins(dp(this, 34), dp(this, 26), dp(this, 34), 0);
        body.addView(captureWave, wave);
        if (capture == null) captureWave.freeze();
        FrameLayout stop = Ui.iconButton(this, STOP, "Finish recording", this::finishRecording);
        stop.setBackground(Ui.rounded(this, transcribing ? Ui.RAISED : Ui.RED, 28, 0));
        stop.removeAllViews();
        int glyphSize = dp(this, 24);
        stop.addView(new Ui.Glyph(this, STOP, Ui.INK), new FrameLayout.LayoutParams(glyphSize, glyphSize, Gravity.CENTER));
        int diameter = dp(this, 56);
        LinearLayout.LayoutParams position = new LinearLayout.LayoutParams(diameter, diameter);
        position.gravity = Gravity.CENTER_HORIZONTAL;
        position.topMargin = dp(this, 32);
        body.addView(stop, position);
        stop.setEnabled(!transcribing && !confirmedRecording);
        add(body, centered(transcribing ? "Processing on your computer" : "Tap to finish", 16, Ui.TEXT, 500, 28), 20);
        add(body, Ui.textAction(this, "Cancel recording", () -> {
            cancelVoiceWork();
            pendingAudio = null;
            show(Page.DICTATE);
        }), 8);
        space(body, 20);
    }

    private String clock(int seconds) {
        return String.format(Locale.ROOT, "%02d:%02d", seconds / 60, seconds % 60);
    }

    private void startRecording(boolean sample) {
        if (!microphoneGranted()) {
            show(Page.MICROPHONE);
            return;
        }
        if (!preferences.modelInstalled()) {
            show(Page.MODEL);
            return;
        }
        cancelCheck();
        cancelVoiceWork();
        pendingAudio = null;
        recordingError = "";
        elapsed = 0;
        int session = voiceGeneration;
        capture = new AudioCapture(ui, new AudioCapture.Listener() {
            @Override public void level(float level, int seconds) {
                if (session != voiceGeneration) return;
                if (captureWave != null) captureWave.update(level);
                if (elapsed != seconds) {
                    elapsed = seconds;
                    if (captureClock != null) captureClock.setText(clock(seconds));
                }
            }

            @Override public void complete(byte[] wav, String error) {
                if (session != voiceGeneration) return;
                capture = null;
                boolean confirmed = confirmedRecording;
                confirmedRecording = false;
                if (error != null) {
                    recordingError = error;
                    page = sample ? Page.VOICE : Page.DICTATE;
                    render();
                } else {
                    pendingAudio = wav;
                    elapsed = AudioCapture.seconds(wav);
                    if (confirmed) sendRecording(sample);
                    else render();
                }
            }
        }, sample ? 10 : 60);
        if (!sample) page = Page.RECORDING;
        render();
        capture.start();
    }

    private void finishRecording() {
        if (capture != null && !confirmedRecording) {
            confirmedRecording = true;
            capture.stop();
            render();
        } else if (pendingAudio != null && !transcribing) {
            sendRecording(page == Page.VOICE);
        }
    }

    private void sendRecording(boolean sample) {
        byte[] wav = pendingAudio;
        EngineClient.Endpoint endpoint = preferences.endpoint();
        if (wav == null || endpoint == null) return;
        int session = voiceGeneration;
        String language = preferences.language();
        recordingError = "";
        detecting = sample;
        transcribing = !sample;
        if (!sample) page = Page.RECORDING;
        render();
        voiceRequest = network.submit(() -> {
            try {
                String result = sample ? EngineClient.detectLanguage(endpoint, wav)
                        : EngineClient.transcribe(endpoint, wav, language);
                ui.post(() -> {
                    if (session != voiceGeneration) return;
                    detecting = false;
                    transcribing = false;
                    pendingAudio = null;
                    engineOnline = true;
                    if (sample) {
                        if (preferences.languages().contains(result)) detectedLanguage = result;
                        else recordingError = "Choose a language for dictation.";
                        render();
                    } else {
                        var item = new Preferences.Entry(result, System.currentTimeMillis(), AudioCapture.seconds(wav), language);
                        preferences.addTranscript(item);
                        openReview(item);
                    }
                });
            } catch (InterruptedException cancelled) {
                Thread.currentThread().interrupt();
            } catch (Exception failure) {
                ui.post(() -> {
                    if (session != voiceGeneration) return;
                    detecting = false;
                    transcribing = false;
                    recordingError = failure.getMessage() == null ? "Could not process this recording." : failure.getMessage();
                    if (failure instanceof EngineClient.Unavailable) engineOnline = false;
                    if (sample) pendingAudio = null;
                    page = sample ? Page.VOICE : Page.RESTORE;
                    render();
                });
            }
        });
    }

    private void cancelVoiceWork() {
        voiceGeneration++;
        if (capture != null) capture.cancel();
        if (voiceRequest != null) voiceRequest.cancel(true);
        capture = null;
        voiceRequest = null;
        confirmedRecording = false;
        transcribing = false;
        detecting = false;
    }

    private void restoreScreen(LinearLayout body) {
        add(body, engineCard(70), 14);
        add(body, line("Let's restore\nyour connection", 28, Ui.TEXT, 600, 1.3f, 86), 40);
        add(body, infoCard("Your recording is safe", elapsed + " seconds saved on this device.\n"
                + "Your audio has not been transcribed yet.", 118), 27);
        add(body, line("Check that your computer is on and\nthe engine can be reached on this network.",
                14, Ui.MUTED, 400, 1.45f, 62), 29);
        add(body, Ui.action(this, "Reconnect and transcribe", true, () -> sendRecording(false)), 39);
        add(body, Ui.action(this, "Change engine", false, () -> show(Page.CONNECT)), 12);
        add(body, centered("Audio is sent only when you reconnect.", 11, Ui.MUTED, 400, 22), 9);
        if (!recordingError.isEmpty()) add(body, line(recordingError, 12, Ui.AMBER, 400, 1.45f, 20), 8);
        space(body, 24);
    }

    private void modelScreen(LinearLayout body) {
        boolean installed = preferences.modelInstalled();
        String size = preferences.modelSize() > 0 ? Math.round(preferences.modelSize() / 1_000_000f) + " MB" : "";
        add(body, Ui.caption(this, "SPEECH MODEL"), 23);
        add(body, line(installed ? "Model on\nyour engine" : "Set up a model\non your engine",
                28, Ui.TEXT, 600, 1.3f, 84), 24);
        add(body, line(installed ? engineName() + " transcribes your recordings."
                        : engineName() + " needs a speech model to\ntranscribe your recordings.",
                14, Ui.MUTED, 400, 1.45f, 68), 17);
        LinearLayout card = Ui.card(this, Ui.SELECTED, 20);
        card.setMinimumHeight(dp(this, 154));
        add(card, line(preferences.modelName(), 21, Ui.TEXT, 600, 1.3f, 32), 0);
        add(card, line(size.isEmpty() ? (installed ? "Ready" : "Speech model")
                : size + (installed ? " · Ready" : ""), 13, Ui.MUTED, 500, 1.45f, 24), 8);
        add(card, line((installed ? "Installed on " : "Download to ") + engineName() + ".\nNo model is stored on your phone.",
                12, Ui.MUTED, 400, 1.45f, 40), 12);
        add(body, card, 24);
        if (!installed) {
            add(body, line("Requires model management access\non the connected engine.", 12, Ui.MUTED, 400, 1.45f, 54), 30);
            String label = checking ? "Downloading to engine…" : "Download to engine" + (size.isEmpty() ? "" : " · " + size);
            TextView action = Ui.action(this, label, true, this::downloadModel);
            action.setEnabled(!checking);
            add(body, action, 19);
        } else if (preferences.needsVoiceSetup()) {
            add(body, Ui.action(this, "Continue setup", true, () -> show(nextSetupPage())), 24);
        }
        if (!connectionError.isEmpty()) add(body, line(connectionError, 13, Ui.AMBER, 500, 1.45f, 24), 8);
        add(body, Ui.action(this, "Back to Settings", false, () -> show(Page.SETTINGS)), 12);
        space(body, 24);
    }

    private void downloadModel() {
        EngineClient.Endpoint endpoint = preferences.endpoint();
        if (endpoint == null || checking) return;
        String model = preferences.model();
        checking = true;
        connectionError = "";
        int generation = ++checkGeneration;
        render();
        connectionCheck = network.submit(() -> {
            try {
                var result = EngineClient.downloadModel(endpoint, model);
                ui.post(() -> {
                    if (generation != checkGeneration) return;
                    checking = false;
                    preferences.saveEngine(endpoint, result);
                    page = pendingAudio != null ? Page.RESTORE : preferences.needsVoiceSetup() ? nextSetupPage() : Page.MODEL;
                    render();
                });
            } catch (InterruptedException cancelled) {
                Thread.currentThread().interrupt();
            } catch (Exception error) {
                ui.post(() -> {
                    if (generation != checkGeneration) return;
                    checking = false;
                    connectionError = error.getMessage() == null ? "The engine could not download the model." : error.getMessage();
                    render();
                });
            }
        });
    }

    private void historyScreen(LinearLayout body) {
        TextView context = Ui.caption(this, "YOUR TRANSCRIPTS");
        context.setMinHeight(dp(this, 20));
        add(body, context, 24);
        add(body, line("History", 30, Ui.TEXT, 600, 1.3f, 48), 16);
        LinearLayout results = Ui.column(this);
        EditText search = field("Search transcripts", "Search transcripts", "",
                InputType.TYPE_CLASS_TEXT, query -> historyResults(results, query));
        // History already presents the in-app recording button while the search field is focused.
        search.setPrivateImeOptions(DictationService.HIDE_FLOATING_MIC);
        add(body, search, 20);
        add(body, results, 27);
        historyResults(results, "");
        add(body, centered("History is saved on this device", 11, Ui.MUTED, 400, 24), 38);
        if (!preferences.history().isEmpty()) {
            add(body, Ui.textAction(this, "Clear history", () -> new AlertDialog.Builder(this)
                    .setTitle("Clear dictation history?")
                    .setMessage("This removes saved transcriptions from this device.")
                    .setNegativeButton("Cancel", null).setPositiveButton("Clear", (dialog, button) -> {
                        preferences.storage.edit().remove("history").apply();
                        render();
                    }).show()), 0);
        }
        space(body, 72);
    }

    private void historyResults(LinearLayout results, String query) {
        results.removeAllViews();
        String match = query.toLowerCase(Locale.ROOT);
        for (Preferences.Entry entry : preferences.history()) {
            if (!entry.text().toLowerCase(Locale.ROOT).contains(match)) continue;
            String time = historyTime(entry.time()) + (entry.seconds() > 0 ? " · " + entry.seconds() + " s" : "");
            LinearLayout card = Ui.card(this);
            card.setMinimumHeight(dp(this, 103));
            add(card, line(time, 11, Ui.MUTED, 400, 1.45f, 22), 0);
            TextView preview = line(entry.text(), 14, Ui.TEXT, 400, 1.45f, 24);
            preview.setMaxLines(2);
            preview.setEllipsize(android.text.TextUtils.TruncateAt.END);
            add(card, preview, 8);
            card.setOnClickListener(view -> openReview(entry));
            add(results, card, results.getChildCount() == 0 ? 0 : 16);
        }
        if (results.getChildCount() == 0) {
            String title = query.isBlank() ? "No saved dictations yet" : "No matching transcriptions";
            String description = preferences.historyEnabled() ? "Completed dictations appear here." : "Enable history in Settings to save future text.";
            add(results, infoCard(title, description, 103), 0);
        }
    }

    private String historyTime(long millis) {
        var timestamp = Instant.ofEpochMilli(millis).atZone(ZoneId.systemDefault());
        LocalDate today = LocalDate.now();
        String day = timestamp.toLocalDate().equals(today) ? "Today"
                : timestamp.toLocalDate().equals(today.minusDays(1)) ? "Yesterday"
                : DateFormat.getDateInstance(DateFormat.MEDIUM, Locale.ENGLISH).format(new Date(millis));
        return day + " · " + timestamp.format(DateTimeFormatter.ofPattern("HH:mm", Locale.ROOT));
    }

    private void openReview(Preferences.Entry item) {
        persistReview();
        transcript = item;
        reviewDraft = item.text();
        show(Page.REVIEW);
    }

    private void reviewScreen(LinearLayout body, FrameLayout stage) {
        if (transcript == null) return;
        add(body, engineCard(70), 14);
        add(body, line("Review your text", 28, Ui.TEXT, 600, 1.3f, 46), 36);
        String duration = transcript.seconds() > 0 ? " · " + transcript.seconds() + " s" : "";
        add(body, line(languageName(transcript.language()) + duration + " · Transcription complete",
                12, Ui.GREEN, 500, 1.45f, 24), 9);
        LinearLayout editor = Ui.card(this, Ui.SURFACE, 20);
        editor.setMinimumHeight(dp(this, 224));
        EditText text = field("Transcript editor", "", reviewDraft, InputType.TYPE_CLASS_TEXT
                | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES | InputType.TYPE_TEXT_FLAG_MULTI_LINE, value -> reviewDraft = value);
        text.setTextSize(17);
        text.setLineHeight(Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 17 * 1.45f,
                getResources().getDisplayMetrics())));
        text.setGravity(Gravity.TOP);
        text.setBackground(null);
        text.setPadding(0, 0, 0, 0);
        text.setMinLines(5);
        editor.addView(text, new LinearLayout.LayoutParams(-1, -2, 1));
        add(editor, line("Tap the text to edit", 11, Ui.SUBTLE, 400, 1.45f, 18), 12);
        add(body, editor, 22);
        LinearLayout actions = Ui.row(this);
        actions.addView(Ui.action(this, "Copy text", true, this::copyText), new LinearLayout.LayoutParams(0, -2, 1));
        LinearLayout.LayoutParams share = new LinearLayout.LayoutParams(0, -2, 1);
        share.setMarginStart(dp(this, 12));
        actions.addView(Ui.action(this, "Share", false, this::shareText), share);
        add(body, actions, 35);
        add(body, centered(preferences.historyEnabled() ? "Your text is saved in History." : "History is off.",
                11, Ui.MUTED, 400, 22), 20);
        space(body, 58);
        copiedNotice = line("✓   Text copied", 13, Ui.TEXT, 500, 1.45f, 40);
        copiedNotice.setGravity(Gravity.CENTER_VERTICAL);
        copiedNotice.setPadding(dp(this, 16), 0, dp(this, 16), 0);
        copiedNotice.setBackground(Ui.rounded(this, Ui.RAISED, 10, Ui.BORDER));
        copiedNotice.setVisibility(View.GONE);
        FrameLayout.LayoutParams feedback = new FrameLayout.LayoutParams(-1, dp(this, 40), Gravity.BOTTOM);
        int margin = dp(this, 48 + Math.max(0, getResources().getConfiguration().screenWidthDp - 500) / 2);
        feedback.setMargins(margin, 0, margin, dp(this, 12));
        stage.addView(copiedNotice, feedback);
    }

    private void persistReview() {
        if (transcript == null || transcript.text().equals(reviewDraft)) return;
        preferences.updateTranscript(transcript, reviewDraft);
        transcript = new Preferences.Entry(reviewDraft, transcript.time(), transcript.seconds(), transcript.language());
    }

    private void copyText() {
        if (reviewDraft.isBlank()) return;
        persistReview();
        getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("Transcription", reviewDraft));
        TextView notice = copiedNotice;
        if (notice != null) {
            notice.setVisibility(View.VISIBLE);
            ui.postDelayed(() -> notice.setVisibility(View.GONE), 1_800);
        }
    }

    private void shareText() {
        if (reviewDraft.isBlank()) return;
        persistReview();
        var input = getWindow().getInsetsController();
        if (input != null) input.hide(WindowInsets.Type.ime());
        Dialog dialog = new Dialog(this);
        LinearLayout sheet = Ui.card(this, Ui.SURFACE, 24);
        sheet.setPadding(dp(this, 24), dp(this, 12), dp(this, 24), dp(this, 24));
        sheet.setMinimumHeight(dp(this, 284));
        View grip = new View(this);
        grip.setBackground(Ui.rounded(this, Ui.SUBTLE, 2, 0));
        LinearLayout.LayoutParams handle = new LinearLayout.LayoutParams(dp(this, 44), dp(this, 4));
        handle.gravity = Gravity.CENTER_HORIZONTAL;
        sheet.addView(grip, handle);
        add(sheet, line("Share text", 20, Ui.TEXT, 600, 1.3f, 32), 22);
        TextView preview = line(reviewDraft, 14, Ui.MUTED, 400, 1.45f, 28);
        preview.setMaxLines(1);
        preview.setEllipsize(android.text.TextUtils.TruncateAt.END);
        add(sheet, preview, 18);
        LinearLayout actions = Ui.row(this);
        shareOption(actions, PHONE, "Messages", () -> {
            dialog.dismiss();
            launchShare(new Intent(Intent.ACTION_SENDTO, Uri.parse("smsto:")).putExtra("sms_body", reviewDraft));
        });
        shareOption(actions, SHARE, "E-mail", () -> {
            dialog.dismiss();
            launchShare(new Intent(Intent.ACTION_SENDTO, Uri.parse("mailto:")).putExtra(Intent.EXTRA_TEXT, reviewDraft));
        });
        shareOption(actions, GLOBE, "More", () -> {
            dialog.dismiss();
            openShareSheet();
        });
        add(sheet, actions, 42);
        dialog.setContentView(sheet);
        dialog.show();
        var window = dialog.getWindow();
        if (window != null) {
            window.setBackgroundDrawableResource(android.R.color.transparent);
            window.setGravity(Gravity.BOTTOM);
            window.setLayout(-1, -2);
            var attrs = window.getAttributes();
            var system = getWindow().getDecorView().getRootWindowInsets();
            int navigation = system == null ? 0 : system.getInsets(WindowInsets.Type.navigationBars()).bottom;
            attrs.y = dp(this, 72) + Math.max(0, dp(this, 34) - navigation);
            window.setAttributes(attrs);
        }
    }

    private void shareOption(LinearLayout row, Ui.Glyph.Kind kind, String label, Runnable run) {
        LinearLayout item = Ui.column(this);
        item.setGravity(Gravity.CENTER_HORIZONTAL);
        item.addView(Ui.iconButton(this, kind, label, run), dp(this, 52), dp(this, 52));
        add(item, centered(label, 12, Ui.TEXT, 400, 20), 10);
        row.addView(item, new LinearLayout.LayoutParams(0, -2, 1));
    }

    private void launchShare(Intent intent) {
        try {
            startActivity(intent);
        } catch (ActivityNotFoundException missing) {
            openShareSheet();
        }
    }

    private void openShareSheet() {
        startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain")
                .putExtra(Intent.EXTRA_TEXT, reviewDraft), "Share transcription"));
    }

    private void askMicrophone() {
        requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO}, MICROPHONE_REQUEST);
    }

    private void openAppPermissions() {
        startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + getPackageName())));
    }

    private void openAccessibility() { startActivity(new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)); }

    private void connect() {
        try {
            EngineClient.Endpoint endpoint = EngineClient.Endpoint.parse(addressDraft, portDraft);
            check(endpoint, true);
        } catch (IllegalArgumentException invalid) {
            connectionError = invalid.getMessage();
            render();
        }
    }

    private void verifySavedEngine() {
        EngineClient.Endpoint endpoint = preferences.endpoint();
        if (endpoint != null) check(endpoint, false);
    }

    private void check(EngineClient.Endpoint endpoint, boolean finishSetup) {
        if (checking) return;
        checking = true;
        connectionError = "";
        int generation = ++checkGeneration;
        if (finishSetup) render();
        connectionCheck = network.submit(() -> {
            try {
                EngineClient.Status status = EngineClient.inspect(endpoint);
                runOnUiThread(() -> {
                    if (generation != checkGeneration) return;
                    checking = false;
                    engineOnline = true;
                    boolean firstConnection = preferences.endpoint() == null;
                    preferences.saveEngine(endpoint, status);
                    if (finishSetup) {
                        if (firstConnection) preferences.storage.edit().putBoolean("voice_setup_pending", true).apply();
                        page = pendingAudio != null && status.installed() ? Page.RESTORE : nextSetupPage();
                    }
                    if (finishSetup || !(getCurrentFocus() instanceof EditText)) render();
                });
            } catch (InterruptedException cancelled) {
                Thread.currentThread().interrupt();
            } catch (Exception error) {
                runOnUiThread(() -> {
                    if (generation != checkGeneration) return;
                    checking = false;
                    engineOnline = false;
                    connectionError = error.getMessage() == null ? "Cannot connect to the speech engine." : error.getMessage();
                    if (finishSetup || !(getCurrentFocus() instanceof EditText)) render();
                });
            }
        });
    }

    private void cancelCheck() {
        checkGeneration++;
        if (connectionCheck != null) connectionCheck.cancel(true);
        connectionCheck = null;
        checking = false;
    }

    private interface Change { void onChange(String value); }

    private EditText field(String title, String hint, String value, int type, Change change) {
        EditText field = new EditText(this);
        field.setInputType(type);
        field.setTextSize(14);
        field.setTextColor(Ui.TEXT);
        field.setHintTextColor(Ui.SUBTLE);
        field.setTypeface(Ui.type(this, 400));
        field.setHint(hint);
        field.setContentDescription(title);
        field.setText(value);
        field.setMinHeight(dp(this, 48));
        field.setPadding(dp(this, 14), dp(this, 8), dp(this, 14), dp(this, 8));
        field.setBackground(Ui.rounded(this, Ui.FIELD, 10, Ui.BORDER));
        field.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) { }
            @Override public void onTextChanged(CharSequence s, int start, int before, int count) { }
            @Override public void afterTextChanged(Editable editable) { change.onChange(editable.toString()); }
        });
        return field;
    }
}
