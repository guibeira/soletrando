package dev.soletrando.android;

import android.util.Base64;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.util.ArrayList;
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

    record Endpoint(String address, int port, HttpUrl url) {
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
                return new Endpoint(address, port, url);
            } catch (IllegalArgumentException error) {
                throw new IllegalArgumentException("Enter the engine hostname or IP address.");
            }
        }
    }

    record Status(String model, List<String> languages) {}

    static final class Unavailable extends IOException {
        Unavailable(String message) { super(message); }
    }

    static Status inspect(Endpoint endpoint) throws Exception {
        try (Connection connection = new Connection(endpoint)) {
            String model = activeModel(connection);
            JSONArray supported = connection.call("voice::models::list", new JSONObject(), 8)
                    .optJSONArray("whisper_languages");
            List<String> languages = new ArrayList<>();
            if (supported != null) {
                for (int index = 0; index < supported.length(); index++) {
                    String language = supported.optString(index);
                    if (language.matches("[a-z]{2,3}")) languages.add(language);
                }
            }
            return new Status(model, List.copyOf(languages));
        }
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
        JSONObject speech = connection.call("voice::doctor", new JSONObject(), 8).getJSONObject("stt");
        String model = speech.optString("model");
        if (!"whisper_cpp".equals(speech.optString("backend")) || !speech.optBoolean("installed")
                || model.isEmpty() || !speech.isNull("problem")) {
            throw new IOException("Select a ready Whisper model on the connected computer.");
        }
        return model;
    }

    private static final class Connection extends WebSocketListener implements AutoCloseable {
        private final CompletableFuture<Void> ready = new CompletableFuture<>();
        private final ConcurrentHashMap<String, CompletableFuture<JSONObject>> pending = new ConcurrentHashMap<>();
        private final WebSocket socket;

        Connection(Endpoint endpoint) {
            // OkHttp upgrades an HTTP(S) URL to a WebSocket and verifies TLS for HTTPS.
            socket = HTTP.newWebSocket(new Request.Builder().url(endpoint.url()).build(), this);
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
            disconnect(new Unavailable("Check that the connected computer is on and reachable."));
        }

        private void receive(JSONObject message) {
            CompletableFuture<JSONObject> response = pending.get(message.optString("invocation_id"));
            if (response == null) return;
            JSONObject result = message.optJSONObject("result");
            JSONObject error = message.optJSONObject("error");
            if (error != null) {
                String detail = error.optString("message", "The Voice Worker rejected the request.");
                response.completeExceptionally(new IOException(detail.substring(0, Math.min(detail.length(), 240))));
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

        JSONObject call(String function, JSONObject data, int timeout) throws Exception {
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
