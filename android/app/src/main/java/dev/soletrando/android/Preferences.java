package dev.soletrando.android;

import android.content.ComponentName;
import android.content.Context;
import android.content.SharedPreferences;
import android.accessibilityservice.AccessibilityServiceInfo;
import android.view.accessibility.AccessibilityManager;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.List;

final class Preferences {
    private static final int HISTORY_LIMIT = 100;
    static final String FLOATING_MIC = "floating_mic";
    static final String MIC_APPEARANCE = "floating_mic_appearance";
    static final String CLOUD_ENGINE = "cloud_engine";
    final SharedPreferences storage;
    final CloudSessionStore cloudSessions;

    Preferences(Context context) {
        storage = context.getSharedPreferences("soletrando", Context.MODE_PRIVATE);
        cloudSessions = new CloudSessionStore(context);
    }

    EngineClient.Endpoint endpoint() {
        String savedCloud = storage.getString(CLOUD_ENGINE, "");
        if (!savedCloud.isEmpty()) {
            try {
                JSONObject value = new JSONObject(savedCloud);
                return EngineClient.Endpoint.cloud(new CloudClient.Computer(
                        value.getString("team_id"), value.getString("id"), value.getString("name"),
                        value.getString("engine_url"), "", false), cloudSessions.load());
            } catch (JSONException | IllegalArgumentException invalid) {
                return null;
            }
        }
        return manualEndpoint();
    }

    EngineClient.Endpoint manualEndpoint() {
        String address = storage.getString("address", "");
        return address.isEmpty() ? null : EngineClient.Endpoint.parse(address,
                Integer.toString(storage.getInt("port", 49134)));
    }

    void saveEngine(EngineClient.Endpoint endpoint, EngineClient.Status status) {
        String selected = language();
        String language = status.languages().contains(selected) ? selected : "auto";
        SharedPreferences.Editor editor = storage.edit();
        if (endpoint.isCloud()) {
            CloudClient.Computer computer = endpoint.computer();
            try {
                editor.putString(CLOUD_ENGINE, new JSONObject().put("team_id", computer.teamId())
                        .put("id", computer.id()).put("name", computer.name()).put("engine_url", computer.engineUrl()).toString());
            } catch (JSONException invalid) {
                throw new IllegalArgumentException("Cannot save the cloud computer.", invalid);
            }
        } else {
            editor.remove(CLOUD_ENGINE).putString("address", endpoint.address()).putInt("port", endpoint.port());
        }
        editor.putString("model", status.model()).putString("language", language)
                .putString("model_name", status.name()).putBoolean("model_installed", status.installed())
                .putLong("model_size", status.bytes())
                .putString("languages", new JSONArray(status.languages()).toString()).apply();
    }

    String language() { return storage.getString("language", "auto"); }
    String model() { return storage.getString("model", ""); }
    String modelName() { return storage.getString("model_name", model()); }
    boolean modelInstalled() { return storage.getBoolean("model_installed", !model().isEmpty()); }
    long modelSize() { return storage.getLong("model_size", 0); }
    boolean needsVoiceSetup() { return storage.getBoolean("voice_setup_pending", false); }
    boolean setupLanguageConfirmed() { return storage.getBoolean("setup_language_confirmed", false); }

    void beginVoiceSetup() {
        storage.edit().putBoolean("voice_setup_pending", true).remove("setup_language_confirmed").apply();
    }

    void confirmSetupLanguage(String language) {
        storage.edit().putString("language", language).putBoolean("setup_language_confirmed", true).apply();
    }

    void restartVoiceTest() { storage.edit().remove("setup_language_confirmed").apply(); }

    void finishVoiceSetup() {
        storage.edit().remove("voice_setup_pending").remove("setup_language_confirmed").apply();
    }
    boolean floatingMic() { return storage.getBoolean(FLOATING_MIC, true); }
    boolean historyEnabled() { return storage.getBoolean("history_enabled", false); }

    record MicAppearance(int horizontal, int vertical, int size) {
        static final int MIN_SIZE = 48;
        static final int MAX_SIZE = 80;
        static final MicAppearance DEFAULT = new MicAppearance(100, 50, 56);

        MicAppearance {
            horizontal = Math.max(0, Math.min(horizontal, 100));
            vertical = Math.max(0, Math.min(vertical, 100));
            size = Math.max(MIN_SIZE, Math.min(size, MAX_SIZE));
        }
    }

    MicAppearance micAppearance() {
        String saved = storage.getString(MIC_APPEARANCE, "");
        if (saved.isEmpty()) return MicAppearance.DEFAULT;
        String[] values = saved.split(",");
        if (values.length != 3) return MicAppearance.DEFAULT;
        try {
            return new MicAppearance(Integer.parseInt(values[0]), Integer.parseInt(values[1]), Integer.parseInt(values[2]));
        } catch (NumberFormatException invalid) {
            return MicAppearance.DEFAULT;
        }
    }

    void saveMicAppearance(MicAppearance appearance) {
        storage.edit().putString(MIC_APPEARANCE,
                appearance.horizontal() + "," + appearance.vertical() + "," + appearance.size()).apply();
    }

    List<String> languages() {
        List<String> languages = new ArrayList<>();
        languages.add("auto");
        try {
            JSONArray saved = new JSONArray(storage.getString("languages", "[]"));
            for (int index = 0; index < saved.length(); index++) languages.add(saved.getString(index));
        } catch (JSONException ignored) { }
        return languages;
    }

    record Entry(String text, long time, int seconds, String language) {}

    List<Entry> history() {
        List<Entry> items = new ArrayList<>();
        try {
            JSONArray saved = new JSONArray(storage.getString("history", "[]"));
            for (int index = 0; index < saved.length(); index++) {
                JSONObject item = saved.getJSONObject(index);
                items.add(new Entry(item.getString("text"), item.getLong("time"),
                        item.optInt("seconds"), item.optString("language", "auto")));
            }
        } catch (JSONException ignored) { }
        return items;
    }

    void addTranscript(Entry transcript) {
        if (!historyEnabled()) return;
        List<Entry> entries = history();
        entries.add(0, transcript);
        saveHistory(entries);
    }

    void updateTranscript(Entry original, String text) {
        List<Entry> entries = history();
        int index = entries.indexOf(original);
        if (index < 0 || text.isBlank()) return;
        entries.set(index, new Entry(text, original.time(), original.seconds(), original.language()));
        saveHistory(entries);
    }

    private void saveHistory(List<Entry> entries) {
        JSONArray saved = new JSONArray();
        try {
            for (Entry entry : entries.subList(0, Math.min(entries.size(), HISTORY_LIMIT))) {
                saved.put(new JSONObject().put("text", entry.text()).put("time", entry.time())
                        .put("seconds", entry.seconds()).put("language", entry.language()));
            }
            storage.edit().putString("history", saved.toString()).apply();
        } catch (JSONException ignored) { }
    }

    static boolean serviceEnabled(Context context) {
        AccessibilityManager manager = context.getSystemService(AccessibilityManager.class);
        ComponentName expected = new ComponentName(context, DictationService.class);
        return manager.getEnabledAccessibilityServiceList(AccessibilityServiceInfo.FEEDBACK_ALL_MASK)
                .stream().anyMatch(service -> expected.equals(ComponentName.unflattenFromString(service.getId())));
    }
}
