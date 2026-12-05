package dev.soletrando.android;

import static org.junit.Assert.*;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;

import org.json.JSONObject;
import org.junit.Test;

public final class VoiceModelSetupTest {
    @Test public void voiceTestDownloadsOnlyTheDetectionModelWithoutChangingDictation() throws Exception {
        FakeVoice voice = new FakeVoice();
        assertEquals("pt", EngineClient.detectLanguage(voice, "sample"));
        assertEquals(List.of("voice::setup::detect_language"), voice.calls);
        assertTrue(voice.tiny);
        assertEquals("whisper-small", voice.active);
    }

    @Test public void suggestionsMatchTheLanguageAndPreferLighterModels() {
        var tiny = new VoiceModels.Model("whisper-tiny", "Tiny", 78, true, List.of("multilingual"));
        var base = new VoiceModels.Model("whisper-base", "Base", 148, false, List.of("multilingual"));
        var english = new VoiceModels.Model("english-model", "English", 10, true, List.of("en"));
        var large = new VoiceModels.Model("whisper-large-v3-turbo", "Turbo", 1600, false, List.of("multilingual"));
        var catalog = List.of(tiny, english, large, base);
        assertEquals(List.of(base, tiny), VoiceModels.recommend(catalog, List.of("en", "pt"), "pt"));
        assertEquals(List.of(base, tiny, english), VoiceModels.recommend(catalog, List.of("en", "pt"), "en-US"));
        assertTrue(VoiceModels.recommend(catalog, List.of("en", "pt"), "vi").isEmpty());
    }

    @Test public void installsAndActivatesOnlyTheChosenModel() throws Exception {
        FakeVoice voice = new FakeVoice();
        var result = EngineClient.useModel(voice, "whisper-base", "pt", () -> fail("Should activate immediately"));
        assertEquals("whisper-base", result.model());
        assertTrue(result.installed());
        assertEquals(List.of("whisper-base"), voice.downloads);
        assertFalse(voice.tiny);
        assertEquals(List.of("voice::doctor", "voice::models::list", "voice::configuration-id",
                "voice::models::download", "voice::doctor", "configuration::get", "configuration::set",
                "voice::doctor", "voice::models::list"), voice.calls);
    }

    @Test public void installedCurrentModelNeedsNeitherDownloadNorConfigPermission() throws Exception {
        FakeVoice voice = new FakeVoice();
        voice.tiny = true;
        voice.active = "whisper-tiny";
        assertTrue(EngineClient.useModel(voice, voice.active, "pt", () -> {}).installed());
        assertEquals(List.of("voice::doctor", "voice::models::list"), voice.calls);
    }

    @Test public void rejectsAnotherModelIfVoiceCannotSaveConfiguration() throws Exception {
        FakeVoice voice = new FakeVoice();
        voice.denyChanges = true;
        IOException failure = assertThrows(IOException.class,
                () -> EngineClient.useModel(voice, "whisper-base", "pt", () -> {}));
        assertTrue(failure.getMessage().contains("does not allow"));
        assertEquals("whisper-small", voice.active);
    }

    @Test public void rejectsIncompatibleModelWithoutNetworkWrites() {
        FakeVoice voice = new FakeVoice();
        assertThrows(IOException.class, () -> EngineClient.useModel(voice, "whisper-base", "vi", () -> {}));
        assertEquals(List.of("voice::doctor", "voice::models::list"), voice.calls);
    }

    private static final class FakeVoice implements EngineClient.Rpc {
        final List<String> calls = new ArrayList<>();
        final List<String> downloads = new ArrayList<>();
        String active = "whisper-small";
        boolean tiny, base, denyChanges;

        @Override public JSONObject call(String function, JSONObject data, int timeout) throws Exception {
            calls.add(function);
            return switch (function) {
                case "voice::doctor" -> new JSONObject().put("stt", new JSONObject().put("backend", "whisper_cpp")
                        .put("model", active).put("installed", active.equals("whisper-tiny") ? tiny : active.equals("whisper-base") && base));
                case "voice::setup::detect_language" -> {
                    assertEquals("sample", data.getString("pcm16_base64"));
                    tiny = true;
                    yield new JSONObject().put("model", "whisper-tiny").put("language", "pt");
                }
                case "voice::models::list" -> new JSONObject("""
                    {"models":[{"id":"whisper-tiny","name":"Whisper Tiny","kind":"whisper_ggml","languages":["multilingual"],"installed":%s},
                    {"id":"whisper-base","name":"Whisper Base","kind":"whisper_ggml","languages":["multilingual"],"installed":%s},
                    {"id":"piper-pt","kind":"piper_onnx","languages":["pt"],"installed":true}],"whisper_languages":["en","pt"]}
                    """.formatted(tiny, base));
                case "voice::models::download" -> {
                    String id = data.getString("id");
                    downloads.add(id);
                    assertEquals("whisper-base", id);
                    base = true;
                    yield new JSONObject().put("id", id).put("installed", true);
                }
                case "voice::configuration-id" -> new JSONObject().put("id", "test-voice");
                case "configuration::get" -> {
                    assertEquals("test-voice", data.getString("id"));
                    assertTrue(data.getBoolean("raw"));
                    yield new JSONObject("""
                        {"value":{"stt":{"backend":"whisper_cpp","whisper_cpp":{"device":"vulkan","command":"","model":"whisper-small"}},
                        "tts":{"backend":"host"},"models_dir":"${MODELS_DIR}"}}
                        """);
                }
                case "configuration::set" -> {
                    if (denyChanges) throw new EngineClient.RemoteFailure("FORBIDDEN", "Denied");
                    assertEquals("test-voice", data.getString("id"));
                    JSONObject value = data.getJSONObject("value");
                    assertEquals("${MODELS_DIR}", value.getString("models_dir"));
                    assertEquals("host", value.getJSONObject("tts").getString("backend"));
                    JSONObject whisper = value.getJSONObject("stt").getJSONObject("whisper_cpp");
                    assertEquals("vulkan", whisper.getString("device"));
                    assertTrue(base);
                    active = whisper.getString("model");
                    yield new JSONObject();
                }
                default -> throw new AssertionError("Unexpected function " + function);
            };
        }
    }
}
