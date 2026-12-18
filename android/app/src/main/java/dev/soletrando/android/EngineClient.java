package dev.soletrando.android;

import android.util.Base64;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;

import okhttp3.HttpUrl;
import okhttp3.OkHttpClient;
import okhttp3.Request;
import okhttp3.Response;
import okhttp3.WebSocket;
import okhttp3.WebSocketListener;

final class EngineClient {
    private static final OkHttpClient HTTP = new OkHttpClient.Builder()
            .connectTimeout(8, TimeUnit.SECONDS)
            .pingInterval(20, TimeUnit.SECONDS)
            .build();
    private static final OkHttpClient CLOUD_HTTP = HTTP.newBuilder()
            .followRedirects(false).followSslRedirects(false).build();

    record Endpoint(String address, int port, HttpUrl url, CloudClient.Computer computer, CloudClient.Session session) {
        static Endpoint cloud(CloudClient.Computer computer, CloudClient.Session session) {
            HttpUrl url = CloudClient.engineAddress(computer.engineUrl());
            if (url == null) throw new IllegalArgumentException("iii Cloud returned an invalid engine address.");
            return new Endpoint(computer.name(), url.port(), url, computer, session);
        }

        boolean isCloud() { return computer != null; }

        @Override public String toString() { return isCloud() ? "iii Cloud engine" : "Manual engine"; }

        static Endpoint fromQr(String contents) {
            String prefix = "soletrando:engine:v1:";
            if (contents == null || contents.length() > 2048 || !contents.startsWith(prefix)) {
                throw new IllegalArgumentException("Not a Soletrando engine code.");
            }
            java.net.URI uri = java.net.URI.create(contents.substring(prefix.length()));
            boolean secure = "wss".equals(uri.getScheme());
            if ((!secure && !"ws".equals(uri.getScheme())) || uri.getHost() == null
                    || uri.getRawUserInfo() != null || uri.getRawQuery() != null || uri.getRawFragment() != null
                    || !"/".equals(uri.getRawPath())) throw new IllegalArgumentException("Invalid engine code.");
            int port = uri.getPort() == -1 ? (secure ? 443 : 80) : uri.getPort();
            return parse(uri.getScheme() + "://" + uri.getHost(), Integer.toString(port));
        }

        static Endpoint parse(String enteredAddress, String enteredPort) {
            String address = enteredAddress.strip();
            boolean secure = address.startsWith("wss://");
            String host = address.replaceFirst("^wss?://", "");
            if (host.isEmpty() || host.matches(".*[/@?#\\s].*")) {
                throw new IllegalArgumentException("Enter the engine hostname or IP address.");
            }
            int port;
            try {
                port = Integer.parseInt(enteredPort.strip());
                if (port < 1 || port > 65535) throw new NumberFormatException();
            } catch (NumberFormatException error) {
                throw new IllegalArgumentException("Enter a port between 1 and 65535.");
            }
            try {
                HttpUrl url = new HttpUrl.Builder().scheme(secure ? "https" : "http")
                        .host(host).port(port).build();
                return new Endpoint(address, port, url, null, null);
            } catch (IllegalArgumentException error) {
                throw new IllegalArgumentException("Enter the engine hostname or IP address.");
            }
        }
    }

    record Status(String model, String name, long bytes, boolean installed,
                  List<String> languages, List<VoiceModels.Model> models) {}
    record CloudProbe(Status voice, boolean canInstall) {}

    @FunctionalInterface
    interface Rpc {
        JSONObject call(String function, JSONObject data, int timeout) throws Exception;
    }

    static final class InstallUnavailable extends IOException {
        InstallUnavailable() { super("Soletrando cannot add workers to this computer."); }
    }

    static final class RemoteFailure extends IOException {
        private final String code;

        RemoteFailure(String code, String message) {
            super(message);
            this.code = code;
        }

        boolean missing() { return "function_not_found".equalsIgnoreCase(code); }
        boolean denied() { return "FORBIDDEN".equalsIgnoreCase(code) || "UNAUTHORIZED".equalsIgnoreCase(code); }
    }

    static final class Unavailable extends IOException {
        Unavailable(String message) { super(message); }
    }

    static Status inspect(Endpoint endpoint) throws Exception {
        try (Connection connection = new Connection(endpoint)) {
            return inspect(connection, speechStatus(connection));
        }
    }

    private static Status inspect(Rpc connection, JSONObject speech) throws Exception {
        String model = speech.getString("model");
        JSONObject catalog = connection.call("voice::models::list", new JSONObject(), 8);
        JSONArray supported = catalog.optJSONArray("whisper_languages");
        List<String> languages = new ArrayList<>();
        if (supported != null) {
            for (int index = 0; index < supported.length(); index++) {
                String language = supported.optString(index);
                if (language.matches("[a-z]{2,3}")) languages.add(language);
            }
        }
        String name = model;
        long bytes = 0;
        List<VoiceModels.Model> whisper = new ArrayList<>();
        JSONArray models = catalog.optJSONArray("models");
        if (models != null) {
            for (int index = 0; index < models.length(); index++) {
                JSONObject item = models.getJSONObject(index);
                String id = item.optString("id");
                if (model.equals(id)) {
                    name = item.optString("name", model);
                    bytes = item.optLong("size_bytes");
                }
                if (id.isBlank() || !"whisper_ggml".equals(item.optString("kind"))) continue;
                List<String> codes = new ArrayList<>();
                JSONArray declared = item.optJSONArray("languages");
                if (declared != null) for (int i = 0; i < declared.length(); i++) {
                    String code = declared.optString(i);
                    if (!code.isBlank()) codes.add(code);
                }
                whisper.add(new VoiceModels.Model(id, item.optString("name", id), item.optLong("size_bytes"),
                        item.optBoolean("installed"), List.copyOf(codes)));
            }
        }
        return new Status(model, name, bytes, speech.optBoolean("installed"), List.copyOf(languages), List.copyOf(whisper));
    }

    static CloudProbe inspectCloud(Endpoint endpoint) throws Exception {
        if (!endpoint.isCloud()) throw new IllegalArgumentException("Select a cloud computer.");
        try (Connection connection = new Connection(endpoint)) {
            return inspectCloud(connection);
        }
    }

    static CloudProbe inspectCloud(Rpc connection) throws Exception {
        JSONObject speech;
        try {
            speech = speechStatus(connection);
        } catch (RemoteFailure error) {
            if (!error.missing()) throw error;
            return new CloudProbe(null, installTarget(connection) != null);
        }
        return new CloudProbe(inspect(connection, speech), false);
    }

    private static String installTarget(Rpc connection) throws Exception {
        try {
            JSONObject registry = connection.call("engine::functions::list",
                    new JSONObject().put("prefix", "compose::add"), 10);
            JSONArray functions = registry.optJSONArray("functions");
            boolean addAvailable = false;
            if (functions != null) for (int i = 0; i < functions.length(); i++) {
                JSONObject item = functions.optJSONObject(i);
                if (item != null && "compose::add".equals(item.optString("function_id"))) addAvailable = true;
            }
            if (!addAvailable) return null;
            JSONObject compose = connection.call("compose::status", new JSONObject(), 10);
            JSONArray containers = compose.optJSONArray("containers");
            String file = compose.optString("file");
            if (file.isBlank() || containers == null) return null;
            // A configured, stopped Voice belongs to the computer's owner. Do not
            // overwrite its configuration because the function is not live.
            for (int i = 0; i < containers.length(); i++) {
                JSONObject item = containers.optJSONObject(i);
                if (item == null || "voice".equals(item.optString("container"))
                        || "voice".equals(item.optString("worker"))) return null;
            }
            return file;
        } catch (RemoteFailure error) {
            if (error.missing() || error.denied() || "NO_COMPOSE_FILE".equalsIgnoreCase(error.code)) return null;
            throw error;
        }
    }

    static Status installCloudVoice(Endpoint endpoint) throws Exception {
        if (!endpoint.isCloud()) throw new IllegalArgumentException("Select a cloud computer.");
        try (Connection connection = new Connection(endpoint)) {
            return installCloudVoice(connection, () -> Thread.sleep(2000));
        }
    }

    @FunctionalInterface
    interface Wait { void pause() throws InterruptedException; }

    static Status installCloudVoice(Rpc connection, Wait wait) throws Exception {
        JSONObject speech = null;
        try {
            speech = speechStatus(connection);
        } catch (RemoteFailure error) {
            if (!error.missing()) throw error;
        }
        if (speech != null) return inspect(connection, speech);
        String file = installTarget(connection);
        if (file == null) throw new InstallUnavailable();
        // The Voice package defaults to a different backend. Configure only a
        // new worker. Leave the model out of Compose overrides so a choice made
        // during speech setup remains in effect when Compose restarts Voice.
        JSONObject worker = new JSONObject().put("worker", "voice")
                .put("config_override", new JSONObject().put("stt", new JSONObject()
                        .put("backend", "whisper_cpp")
                        .put("whisper_cpp", new JSONObject().put("device", "cpu"))));
        String operation = UUID.randomUUID().toString();
        JSONObject accepted;
        try {
            accepted = connection.call("compose::add", new JSONObject().put("file", file)
                    .put("workers", new JSONArray().put(worker)).put("operation_id", operation), 30);
        } catch (RemoteFailure error) {
            if (error.missing() || error.denied()) throw new InstallUnavailable();
            throw error;
        }
        if (!operation.equals(accepted.optString("operation_id")) || !"accepted".equals(accepted.optString("status"))) {
            throw new IOException("Could not confirm the installation. Check the computer before trying again.");
        }
        long deadline = System.nanoTime() + TimeUnit.MINUTES.toNanos(10);
        while (System.nanoTime() < deadline) {
            JSONObject progress = connection.call("compose::operation",
                    new JSONObject().put("operation_id", operation), 10);
            String state = progress.optString("status");
            if ("succeeded".equals(state)) return inspect(connection, speechStatus(connection));
            if ("failed".equals(state) || "cancelled".equals(state)) {
                throw new IOException("The computer did not finish installing Voice Worker.");
            }
            wait.pause();
        }
        throw new IOException("Installation is taking longer than expected. Check the computer before trying again.");
    }

    static String detectLanguage(Endpoint endpoint, byte[] wav) throws Exception {
        byte[] pcm = Arrays.copyOfRange(wav, 44, Math.min(wav.length, 44 + 10 * 32_000));
        if (pcm.length < 2 * 32_000) throw new IOException("Record a sentence of at least two seconds.");
        try (Connection connection = new Connection(endpoint)) {
            return detectLanguage(connection, Base64.encodeToString(pcm, Base64.NO_WRAP));
        }
    }

    static String detectLanguage(Rpc connection, String base64Sample) throws Exception {
        // Voice downloads Whisper Tiny if needed without selecting it for dictation.
        JSONObject request = new JSONObject().put("pcm16_base64", base64Sample);
        return connection.call("voice::setup::detect_language", request, 360).getString("language");
    }

    static Status useModel(Endpoint endpoint, String id, String language) throws Exception {
        try (Connection connection = new Connection(endpoint)) {
            return useModel(connection, id, language, () -> Thread.sleep(250));
        }
    }

    static Status useModel(Rpc connection, String id, String language, Wait wait) throws Exception {
        Status current = inspect(connection, speechStatus(connection));
        VoiceModels.Model chosen = current.models().stream().filter(model -> model.id().equals(id)
                && model.supports(language, current.languages())).findFirst()
                .orElseThrow(() -> new IOException("This model is not available for the selected language."));
        if (current.model().equals(id) && current.installed()) return current;
        boolean switching = !current.model().equals(id);
        try {
            String configId = null;
            if (switching) {
                configId = connection.call("voice::configuration-id", new JSONObject(), 5).optString("id");
                if (configId.isBlank()) throw new IOException("The engine did not identify its Voice configuration.");
            }
            if (!chosen.installed()) {
                var result = connection.call("voice::models::download", new JSONObject().put("id", id), 1_200);
                if (!id.equals(result.optString("id")) || !result.optBoolean("installed")) {
                    throw new IOException("The engine did not finish installing this model.");
                }
            }
            if (switching) saveModel(connection, configId, id, current.model());
        } catch (RemoteFailure failure) {
            if (failure.denied()) throw new IOException("This engine does not allow you to manage speech models.");
            if (failure.missing()) throw new IOException("This Voice Worker does not support model changes from the app.");
            throw new IOException("Voice could not prepare the selected model. Check the engine and try again.");
        }
        for (int i = 0; i < 20; i++) {
            JSONObject speech = speechStatus(connection);
            if (id.equals(speech.optString("model")) && speech.optBoolean("installed")) {
                return inspect(connection, speech);
            }
            if (i < 19) wait.pause();
        }
        throw new IOException("Voice did not activate the selected model. Check the engine settings.");
    }

    private static void saveModel(Rpc connection, String configId, String id, String previous) throws Exception {
        String active = speechStatus(connection).getString("model");
        if (id.equals(active)) return;
        if (!previous.equals(active)) throw new IOException("The active model changed. Refresh and try again.");
        JSONObject value = connection.call("configuration::get", new JSONObject().put("id", configId)
                .put("raw", true), 8).getJSONObject("value");
        JSONObject stt = value.getJSONObject("stt");
        if (stt.isNull("whisper_cpp")) stt.put("whisper_cpp", new JSONObject());
        JSONObject whisper = stt.getJSONObject("whisper_cpp");
        whisper.put("model", id);
        connection.call("configuration::set", new JSONObject().put("id", configId).put("value", value), 8);
    }

    static String transcribe(Endpoint endpoint, byte[] wav, String language) throws Exception {
        try (Connection connection = new Connection(endpoint)) {
            String model = activeModel(connection);
            JSONObject request = new JSONObject()
                    .put("audio_base64", Base64.encodeToString(wav, Base64.NO_WRAP))
                    .put("language", language);
            JSONObject result = connection.call("voice::transcribe", request, 150);
            if (!"whisper_cpp".equals(result.optString("backend"))
                    || !model.equals(result.optString("model"))) {
                throw new IOException("The speech model changed. Try again.");
            }
            String text = result.optString("text").strip();
            if (text.isEmpty()) throw new IOException("No speech was recognized. Try again.");
            return text;
        }
    }

    private static String activeModel(Connection connection) throws Exception {
        JSONObject speech = speechStatus(connection);
        if (!speech.optBoolean("installed")) throw new IOException("Set up the speech model on the connected computer.");
        return speech.getString("model");
    }

    private static JSONObject speechStatus(Rpc connection) throws Exception {
        JSONObject speech = connection.call("voice::doctor", new JSONObject(), 8).getJSONObject("stt");
        if (!"whisper_cpp".equals(speech.optString("backend")) || speech.optString("model").isEmpty()
                || speech.optBoolean("installed") && !speech.isNull("problem")) {
            throw new IOException("Select a ready Whisper model on the connected computer.");
        }
        return speech;
    }

    static Request connectionRequest(Endpoint endpoint) throws IOException {
        Request.Builder request = new Request.Builder().url(endpoint.url());
        if (endpoint.isCloud()) {
            CloudClient.Session session = endpoint.session();
            if (session == null || session.expired()) throw new CloudClient.Failure("SIGN_IN_REQUIRED", 401);
            if (!endpoint.url().equals(CloudClient.engineAddress(endpoint.computer().engineUrl()))) {
                throw new IllegalArgumentException("iii Cloud returned an invalid engine address.");
            }
            request.header("Authorization", "Bearer " + session.token());
        }
        return request.build();
    }

    private static final class Connection extends WebSocketListener implements AutoCloseable, Rpc {
        private final CompletableFuture<Void> ready = new CompletableFuture<>();
        private final ConcurrentHashMap<String, CompletableFuture<JSONObject>> pending = new ConcurrentHashMap<>();
        private final WebSocket socket;
        private final boolean cloud;

        Connection(Endpoint endpoint) throws IOException {
            cloud = endpoint.isCloud();
            // OkHttp upgrades an HTTP(S) URL to a WebSocket and verifies TLS for HTTPS.
            socket = (cloud ? CLOUD_HTTP : HTTP).newWebSocket(connectionRequest(endpoint), this);
        }

        @Override public void onOpen(WebSocket webSocket, Response response) {
            try {
                JSONObject identity = new JSONObject()
                        .put("name", "soletrando-android-" + UUID.randomUUID())
                        .put("runtime", "java").put("version", "0.1.0").put("os", "android");
                JSONObject message = invocation("engine::workers::register", identity)
                        .put("action", new JSONObject().put("type", "void"));
                if (!webSocket.send(message.toString())) disconnect("Cannot register with the engine.");
            } catch (JSONException error) {
                disconnect("Cannot register with the engine.");
            }
        }

        @Override public void onMessage(WebSocket webSocket, String raw) {
            try {
                JSONObject message = new JSONObject(raw);
                switch (message.optString("type")) {
                    case "workerregistered" -> ready.complete(null);
                    case "registrationrejected" -> disconnect("The engine rejected this connection.");
                    case "ping" -> webSocket.send("{\"type\":\"pong\"}");
                    case "invocationresult" -> receive(message);
                    default -> { }
                }
            } catch (JSONException error) {
                disconnect("The engine returned an invalid response.");
            }
        }

        @Override public void onClosing(WebSocket webSocket, int code, String reason) {
            disconnect(new Unavailable("The engine disconnected."));
            webSocket.close(1000, null);
        }

        @Override public void onFailure(WebSocket webSocket, Throwable failure, Response response) {
            if (cloud && response != null && (response.code() == 401 || response.code() == 403)) {
                disconnect(new CloudClient.Failure("ENGINE_ACCESS_DENIED", response.code()));
                return;
            }
            disconnect(new Unavailable("Check that the connected computer is on and reachable."));
        }

        private void receive(JSONObject message) {
            CompletableFuture<JSONObject> response = pending.get(message.optString("invocation_id"));
            if (response == null) return;
            JSONObject result = message.optJSONObject("result");
            JSONObject error = message.optJSONObject("error");
            if (error != null) {
                String detail = error.optString("message", "The Voice Worker rejected the request.");
                response.completeExceptionally(new RemoteFailure(error.optString("code"),
                        detail.substring(0, Math.min(detail.length(), 240))));
            } else if (result != null) {
                response.complete(result);
            } else {
                response.completeExceptionally(new IOException("Voice returned an unexpected response."));
            }
        }

        private void disconnect(String detail) {
            disconnect(new IOException(detail));
        }

        private void disconnect(IOException error) {
            ready.completeExceptionally(error);
            pending.values().forEach(reply -> reply.completeExceptionally(error));
        }

        @Override public JSONObject call(String function, JSONObject data, int timeout) throws Exception {
            await(ready, 10);
            String id = UUID.randomUUID().toString();
            CompletableFuture<JSONObject> response = new CompletableFuture<>();
            pending.put(id, response);
            try {
                if (!socket.send(invocation(function, data).put("invocation_id", id).toString())) {
                    throw new Unavailable("The engine disconnected.");
                }
                return await(response, timeout);
            } finally {
                pending.remove(id);
            }
        }

        @Override public void close() {
            socket.cancel();
        }

        private static JSONObject invocation(String function, JSONObject data) throws JSONException {
            return new JSONObject().put("type", "invokefunction")
                    .put("function_id", function).put("data", data);
        }

        private static <T> T await(CompletableFuture<T> result, int seconds) throws Exception {
            try {
                return result.get(seconds, TimeUnit.SECONDS);
            } catch (ExecutionException error) {
                if (error.getCause() instanceof IOException cause) throw cause;
                throw new IOException(error.getCause().getMessage(), error.getCause());
            } catch (TimeoutException error) {
                throw new IOException("The speech engine took too long to respond.", error);
            }
        }
    }
}
