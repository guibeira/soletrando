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
    static final String MIC_APPEARANCE = "floating_mic_appearance";
    final SharedPreferences storage;

    Preferences(Context context) {
        storage = context.getSharedPreferences("soletrando", Context.MODE_PRIVATE);
    }

    EngineClient.Endpoint endpoint() {
        String address = storage.getString("address", "");
        return address.isEmpty() ? null : EngineClient.Endpoint.parse(address,
                Integer.toString(storage.getInt("port", 49134)));
    }

    void saveEngine(EngineClient.Endpoint endpoint, EngineClient.Status status) {
        String selected = language();
        String language = status.languages().contains(selected) ? selected : "auto";
        storage.edit().putString("address", endpoint.address()).putInt("port", endpoint.port())
                .putString("model", status.model()).putString("language", language)
                .putString("languages", new JSONArray(status.languages()).toString()).apply();
    }

    String language() { return storage.getString("language", "auto"); }
    String model() { return storage.getString("model", ""); }
    boolean floatingMic() { return storage.getBoolean("floating_mic", true); }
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

    record Entry(String text, long time) {}

    List<Entry> history() {
        List<Entry> items = new ArrayList<>();
        try {
            JSONArray saved = new JSONArray(storage.getString("history", "[]"));
            for (int index = 0; index < saved.length(); index++) {
                JSONObject item = saved.getJSONObject(index);
                items.add(new Entry(item.getString("text"), item.getLong("time")));
            }
        } catch (JSONException ignored) { }
        return items;
    }

    void addTranscript(String text) {
        if (!historyEnabled()) return;
        List<Entry> entries = history();
        entries.add(0, new Entry(text, System.currentTimeMillis()));
        JSONArray saved = new JSONArray();
        try {
            for (Entry entry : entries.subList(0, Math.min(entries.size(), HISTORY_LIMIT))) {
                saved.put(new JSONObject().put("text", entry.text()).put("time", entry.time()));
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
