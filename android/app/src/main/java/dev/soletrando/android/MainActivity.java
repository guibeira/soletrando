package dev.soletrando.android;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.View;
import android.view.WindowInsets;
import android.widget.FrameLayout;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.Switch;
import android.widget.TextView;
import android.widget.Toast;

import java.text.DateFormat;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;

import static dev.soletrando.android.Ui.add;
import static dev.soletrando.android.Ui.dp;

public final class MainActivity extends Activity {
    private enum Page { CONNECT, MICROPHONE, FLOATING_MIC, DICTATE, HISTORY, SETTINGS }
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

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        preferences = new Preferences(this);
        EngineClient.Endpoint endpoint = preferences.endpoint();
        addressDraft = endpoint == null ? "" : endpoint.address();
        portDraft = endpoint == null ? "49134" : Integer.toString(endpoint.port());
        page = nextSetupPage();
        if (saved != null) {
            page = Page.valueOf(saved.getString("page", page.name()));
            addressDraft = saved.getString("address", addressDraft);
            portDraft = saved.getString("port", portDraft);
            practiceDraft = saved.getString("practice", "");
        }
        micPreviouslyGranted = microphoneGranted();
        servicePreviouslyEnabled = Preferences.serviceEnabled(this);
        render();
        if (page == Page.DICTATE) verifySavedEngine();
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
        network.shutdownNow();
        super.onDestroy();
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
        if (preferences.endpoint() == null) return Page.CONNECT;
        if (!microphoneGranted()) return Page.MICROPHONE;
        if (!Preferences.serviceEnabled(this)) return Page.FLOATING_MIC;
        return Page.DICTATE;
    }

    private void show(Page next) {
        cancelCheck();
        var insets = getWindow().getInsetsController();
        if (insets != null) insets.hide(WindowInsets.Type.ime());
        page = next;
        connectionError = "";
        render();
    }

    private void render() {
        LinearLayout root = Ui.column(this);
        root.setBackgroundColor(Ui.CANVAS);
        root.setOnApplyWindowInsetsListener((view, supplied) -> {
            Insets system = supplied.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            Insets keyboard = supplied.getInsets(WindowInsets.Type.ime());
            view.setPadding(system.left, system.top, system.right, Math.max(system.bottom, keyboard.bottom));
            return supplied;
        });

        LinearLayout header = Ui.row(this);
        header.setPadding(dp(this, 24), dp(this, 12), dp(this, 24), dp(this, 12));
        Ui.Mic mark = new Ui.Mic(this, Ui.INK);
        mark.setBackground(Ui.rounded(this, Ui.TEXT, 9, 0));
        mark.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        header.addView(mark, dp(this, 36), dp(this, 36));
        TextView brand = Ui.text(this, "Soletrando", 19, Ui.TEXT, 650);
        brand.setPadding(dp(this, 10), 0, 0, 0);
        header.addView(brand);
        root.addView(header, -1, -2);

        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        LinearLayout body = Ui.column(this);
        body.setPadding(dp(this, 24), dp(this, 12), dp(this, 24), dp(this, 24));
        body.setFocusableInTouchMode(true);
        scroll.addView(body);
        root.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));

        switch (page) {
            case CONNECT -> connectScreen(body);
            case MICROPHONE -> microphoneScreen(body);
            case FLOATING_MIC -> floatingScreen(body);
            case DICTATE -> dictateScreen(body);
            case HISTORY -> historyScreen(body);
            case SETTINGS -> settingsScreen(body);
        }
        if (page == Page.DICTATE || page == Page.HISTORY || page == Page.SETTINGS) {
            LinearLayout nav = Ui.row(this);
            nav.setPadding(dp(this, 12), dp(this, 8), dp(this, 12), dp(this, 8));
            nav.setBackground(Ui.rounded(this, Ui.SURFACE, 0, Ui.BORDER));
            navigation(nav, Page.DICTATE, "Dictate");
            navigation(nav, Page.HISTORY, "History");
            navigation(nav, Page.SETTINGS, "Settings");
            root.addView(nav, -1, -2);
        }
        setContentView(root);
        body.requestFocus();
    }

    private void navigation(LinearLayout nav, Page target, String label) {
        TextView button = Ui.action(this, label, target == page, () -> show(target));
        LinearLayout.LayoutParams layout = new LinearLayout.LayoutParams(0, dp(this, 48), 1);
        layout.setMargins(dp(this, 4), 0, dp(this, 4), 0);
        nav.addView(button, layout);
    }

    private void title(LinearLayout body, String heading, String description) {
        add(body, Ui.text(this, heading, 28, Ui.TEXT, 700), 8);
        if (description != null) add(body, Ui.text(this, description, 14, Ui.MUTED, 400), 8);
    }

    private LinearLayout detail(String heading, String text) {
        LinearLayout card = Ui.card(this);
        add(card, Ui.text(this, heading, 15, Ui.TEXT, 650), 0);
        add(card, Ui.text(this, text, 13, Ui.MUTED, 400), 4);
        return card;
    }

    private void connectScreen(LinearLayout body) {
        title(body, "Connect your engine", "Enter the address and port of an iii engine running Voice.");
        add(body, Ui.text(this, "Address", 13, Ui.TEXT, 600), 24);
        EditText address = field("Address", "Computer name or IP address", addressDraft,
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI, draft -> addressDraft = draft);
        add(body, address, 8);
        add(body, Ui.text(this, "Port", 13, Ui.TEXT, 600), 16);
        EditText port = field("Port", "49134", portDraft, InputType.TYPE_CLASS_NUMBER, draft -> portDraft = draft);
        add(body, port, 8);
        address.setEnabled(!checking);
        port.setEnabled(!checking);
        if (!connectionError.isEmpty()) add(body, Ui.text(this, connectionError, 13, Ui.AMBER, 500), 12);
        TextView check = Ui.action(this, checking ? "Checking connection…" : "Check connection", true, () -> connect());
        check.setEnabled(!checking);
        add(body, check, 24);
        add(body, detail("Speech engine", "Your audio is processed on the connected computer."), 16);
        if (preferences.endpoint() != null) add(body, Ui.action(this, "Back to Settings", false, () -> show(Page.SETTINGS)), 12);
    }

    private void microphoneScreen(LinearLayout body) {
        title(body, "Set up your microphone", "Allow microphone access to record your voice on this phone.");
        add(body, detail("Microphone access", "The microphone turns on when you tap the floating mic."), 24);
        add(body, Ui.action(this, "Allow microphone", true, this::askMicrophone), 24);
        add(body, Ui.action(this, "Open app permissions", false, this::openAppPermissions), 8);
    }

    private void floatingScreen(LinearLayout body) {
        title(body, "Type with your voice", "Use the floating mic next to an editable field with your usual keyboard.");
        add(body, detail("Enable Soletrando", "In Accessibility, open installed apps and enable Soletrando floating mic."), 24);
        add(body, detail("Confirm before inserting", "Tap the mic, speak, then tap OK to send the recording to your engine."), 12);
        add(body, Ui.action(this, "Enable floating mic", true, this::openAccessibility), 24);
        add(body, Ui.action(this, "Open app", false, () -> show(Page.DICTATE)), 8);
    }

    private void dictateScreen(LinearLayout body) {
        add(body, engineCard(), 0);
        title(body, "What will you\nwrite today?", languageName(preferences.language()) + " · " + preferences.model());
        LinearLayout practice = detail("Try voice typing", "Focus the field, tap the floating mic, then tap OK.");
        EditText field = field("Practice field", "Write something here", practiceDraft,
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                        | InputType.TYPE_TEXT_FLAG_MULTI_LINE, draft -> practiceDraft = draft);
        field.setMinLines(3);
        field.setMaxLines(6);
        add(practice, field, 12);
        add(body, practice, 24);
        if (!microphoneGranted() || !Preferences.serviceEnabled(this)) {
            add(body, Ui.action(this, "Finish voice setup", true, () -> show(nextSetupPage())), 16);
        } else if (!preferences.floatingMic()) {
            add(body, Ui.action(this, "Enable floating mic in Settings", false, () -> show(Page.SETTINGS)), 16);
        }
    }

    private LinearLayout engineCard() {
        EngineClient.Endpoint endpoint = preferences.endpoint();
        String state = Boolean.TRUE.equals(engineOnline) ? "Engine connected"
                : Boolean.FALSE.equals(engineOnline) ? "Engine offline" : "Speech engine";
        return detail(state, endpoint == null ? "Choose a computer" : endpoint.address() + " · " + endpoint.port());
    }

    private void settingsScreen(LinearLayout body) {
        title(body, "Settings", null);
        LinearLayout engine = engineCard();
        add(engine, Ui.action(this, "Change engine", false, () -> show(Page.CONNECT)), 12);
        add(engine, Ui.action(this, "Check connection", false, this::verifySavedEngine), 8);
        if (!connectionError.isEmpty()) add(engine, Ui.text(this, connectionError, 13, Ui.AMBER, 500), 8);
        add(body, engine, 16);
        add(body, Ui.action(this, "Speech language · " + languageName(preferences.language()), false, this::chooseLanguage), 12);
        add(body, detail("Model on engine", preferences.model() + " · whisper.cpp"), 12);
        LinearLayout floatingMic = settingSwitch("Floating mic", "Drag the mic to move it while it is idle.",
                "floating_mic", preferences.floatingMic());
        add(floatingMic, Ui.action(this, "Position and size", false, this::chooseMicAppearance), 8);
        add(body, floatingMic, 12);
        add(body, Ui.action(this, microphoneGranted() ? "Microphone permissions" : "Allow microphone", false,
                microphoneGranted() ? this::openAppPermissions : this::askMicrophone), 12);
        add(body, Ui.action(this, "Accessibility settings", false, this::openAccessibility), 12);
        add(body, settingSwitch("Keep dictation history", "Save future transcriptions on this device.",
                "history_enabled", preferences.historyEnabled()), 12);
    }

    private LinearLayout settingSwitch(String heading, String text, String key, boolean checked) {
        LinearLayout card = detail(heading, text);
        Switch toggle = new Switch(this);
        toggle.setContentDescription(heading);
        toggle.setChecked(checked);
        toggle.setOnCheckedChangeListener((button, enabled) -> preferences.storage.edit().putBoolean(key, enabled).apply());
        add(card, toggle, 8);
        return card;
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
                    preferences.storage.edit().putString("language", choices.get(index)).apply();
                    dialog.dismiss();
                    render();
                }).setNegativeButton("Cancel", null).show();
    }

    private static String languageName(String code) {
        return "auto".equals(code) ? "Automatic language" : Locale.forLanguageTag(code).getDisplayLanguage(Locale.ENGLISH);
    }

    private void historyScreen(LinearLayout body) {
        title(body, "History", "Transcriptions saved on this device.");
        LinearLayout results = Ui.column(this);
        add(body, field("Search transcripts", "Search transcripts", "",
                InputType.TYPE_CLASS_TEXT, query -> historyResults(results, query)), 16);
        add(body, results, 4);
        historyResults(results, "");
        if (!preferences.history().isEmpty()) {
            add(body, Ui.action(this, "Clear history", false, () -> new AlertDialog.Builder(this)
                    .setTitle("Clear dictation history?")
                    .setMessage("This removes saved transcriptions from this device.")
                    .setNegativeButton("Cancel", null).setPositiveButton("Clear", (dialog, button) -> {
                        preferences.storage.edit().remove("history").apply();
                        render();
                    }).show()), 16);
        }
    }

    private void historyResults(LinearLayout results, String query) {
        results.removeAllViews();
        String match = query.toLowerCase(Locale.ROOT);
        DateFormat date = DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT);
        for (Preferences.Entry entry : preferences.history()) {
            if (!entry.text().toLowerCase(Locale.ROOT).contains(match)) continue;
            LinearLayout card = detail(date.format(new Date(entry.time())), entry.text());
            card.setOnClickListener(view -> showTranscript(entry.text()));
            add(results, card, 12);
        }
        if (results.getChildCount() == 0) {
            add(results, detail(query.isBlank() ? "No saved dictations yet" : "No matching transcriptions",
                    preferences.historyEnabled() ? "Completed dictations appear here." : "Enable history in Settings to save future text."), 12);
        }
    }

    private void showTranscript(String text) {
        new AlertDialog.Builder(this).setTitle("Transcription").setMessage(text)
                .setNeutralButton("Copy", (dialog, button) -> {
                    getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("Transcription", text));
                    Toast.makeText(this, "Copied", Toast.LENGTH_SHORT).show();
                }).setPositiveButton("Share", (dialog, button) -> startActivity(Intent.createChooser(
                        new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), "Share transcription")))
                .setNegativeButton("Close", null).show();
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
                    preferences.saveEngine(endpoint, status);
                    if (finishSetup) page = nextSetupPage();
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
        field.setPadding(dp(this, 12), dp(this, 10), dp(this, 12), dp(this, 10));
        field.setBackground(Ui.rounded(this, Ui.FIELD, 10, Ui.BORDER));
        field.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) { }
            @Override public void onTextChanged(CharSequence s, int start, int before, int count) { }
            @Override public void afterTextChanged(Editable editable) { change.onChange(editable.toString()); }
        });
        return field;
    }
}
