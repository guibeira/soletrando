package dev.soletrando.android;

import static org.junit.Assert.*;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;

import org.json.JSONObject;
import org.junit.Test;

public final class CloudVoiceTest {
    @Test public void existingVoiceDoesNotOfferAnInstallOrChangeSettings() throws Exception {
        FakeEngine engine = new FakeEngine();
        engine.voice = true;
        var result = EngineClient.inspectCloud(engine);
        assertEquals("whisper-tiny", result.voice().model());
        assertFalse(result.canInstall());
        assertEquals(List.of("voice::doctor", "voice::models::list"), engine.calls);
        assertNotNull(EngineClient.installCloudVoice(engine, () -> fail("nothing to wait for")));
        assertFalse(engine.calls.contains("compose::add"));
    }

    @Test public void missingVoiceIsInstalledOnlyOnRequestAndVerifiedAfterComposeFinishes() throws Exception {
        FakeEngine engine = new FakeEngine();
        var before = EngineClient.inspectCloud(engine);
        assertNull(before.voice());
        assertTrue(before.canInstall());
        assertFalse(engine.calls.contains("compose::add"));

        var installed = EngineClient.installCloudVoice(engine, () -> {});
        assertEquals("whisper-tiny", installed.model());
        assertEquals(List.of("en", "pt"), installed.languages());
        assertFalse("Model download remains a separate step", installed.installed());
        assertEquals(List.of("voice::doctor", "engine::functions::list", "compose::status",
                "voice::doctor", "engine::functions::list", "compose::status", "compose::add",
                "compose::operation", "compose::operation", "voice::doctor", "voice::models::list"), engine.calls);
    }

    @Test public void missingPermissionOrStoppedVoiceIsNotOverwritten() throws Exception {
        FakeEngine engine = new FakeEngine();
        engine.declaredVoice = true;
        assertFalse(EngineClient.inspectCloud(engine).canInstall());
        assertThrows(EngineClient.InstallUnavailable.class, () -> EngineClient.installCloudVoice(engine, () -> {}));
        assertFalse(engine.calls.contains("compose::add"));

        engine.declaredVoice = false;
        engine.canAdd = false;
        assertFalse(EngineClient.inspectCloud(engine).canInstall());
        assertThrows(EngineClient.InstallUnavailable.class, () -> EngineClient.installCloudVoice(engine, () -> {}));
        assertFalse(engine.calls.contains("compose::add"));
    }

    @Test public void failedOperationDoesNotClaimThatVoiceIsReady() {
        FakeEngine engine = new FakeEngine();
        engine.failInstall = true;
        assertThrows(java.io.IOException.class, () -> EngineClient.installCloudVoice(engine, () -> {}));
        assertFalse(engine.voice);
        assertFalse(engine.calls.contains("voice::models::list"));
    }

    private static final class FakeEngine implements EngineClient.Rpc {
        final List<String> calls = new ArrayList<>();
        boolean voice, declaredVoice, failInstall;
        boolean canAdd = true;
        String operation;
        int polls;

        @Override public JSONObject call(String function, JSONObject data, int timeout) throws Exception {
            calls.add(function);
            return switch (function) {
                case "voice::doctor" -> {
                    if (!voice) throw new EngineClient.RemoteFailure("function_not_found", "Missing");
                    yield new JSONObject("""
                            {"stt":{"backend":"whisper_cpp","model":"whisper-tiny","installed":false}}
                            """);
                }
                case "voice::models::list" -> new JSONObject("""
                    {"models":[{"id":"whisper-tiny","name":"Whisper tiny","size_bytes":77691713}],
                     "whisper_languages":["en","pt"]}
                    """);
                case "engine::functions::list" -> {
                    assertEquals("compose::add", data.getString("prefix"));
                    yield new JSONObject(canAdd ? "{\"functions\":[{\"function_id\":\"compose::add\"}]}" : "{\"functions\":[]}");
                }
                case "compose::status" -> new JSONObject(declaredVoice
                        ? "{\"file\":\"/project/worker-compose.yaml\",\"containers\":[{\"container\":\"voice\",\"state\":\"stopped\"}]}"
                        : "{\"file\":\"/project/worker-compose.yaml\",\"containers\":[]}");
                case "compose::add" -> {
                    assertEquals("/project/worker-compose.yaml", data.getString("file"));
                    var workers = data.getJSONArray("workers");
                    assertEquals(1, workers.length());
                    var worker = workers.getJSONObject(0);
                    assertEquals("voice", worker.getString("worker"));
                    var stt = worker.getJSONObject("config_override").getJSONObject("stt");
                    assertEquals("whisper_cpp", stt.getString("backend"));
                    assertFalse("Compose must not force Tiny after restart", stt.getJSONObject("whisper_cpp").has("model"));
                    assertEquals("cpu", stt.getJSONObject("whisper_cpp").getString("device"));
                    operation = data.getString("operation_id");
                    UUID.fromString(operation);
                    yield new JSONObject().put("operation_id", operation).put("status", "accepted");
                }
                case "compose::operation" -> {
                    assertEquals(operation, data.getString("operation_id"));
                    if (failInstall) yield new JSONObject().put("status", "failed");
                    voice = ++polls > 1;
                    yield new JSONObject().put("status", voice ? "succeeded" : "running");
                }
                default -> throw new AssertionError("Unexpected function " + function);
            };
        }
    }
}
