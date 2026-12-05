package dev.soletrando.android;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.net.ProtocolException;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.TimeUnit;
import java.util.function.Consumer;

import javax.net.ssl.SSLHandshakeException;
import javax.net.ssl.SSLPeerUnverifiedException;

import okhttp3.Call;
import okhttp3.HttpUrl;
import okhttp3.MediaType;
import okhttp3.OkHttpClient;
import okhttp3.Request;
import okhttp3.RequestBody;
import okhttp3.Response;

final class CloudClient {
    private static final long MAX_RECONNECT_DELAY_SECONDS = 30;
    static final String DASHBOARD = "https://cloud.iii.dev/";
    private static final HttpUrl API = HttpUrl.get(DASHBOARD + "api/v1/");
    private static final MediaType JSON = MediaType.get("application/json");
    private static final OkHttpClient HTTP = new OkHttpClient.Builder()
            .followRedirects(false).followSslRedirects(false)
            .callTimeout(18, TimeUnit.SECONDS).build();

    private final OkHttpClient http;
    private final HttpUrl api;

    CloudClient() { this(HTTP, API); }

    CloudClient(OkHttpClient http, HttpUrl api) {
        this.http = http;
        this.api = api;
    }

    record DeviceCode(String secret, String userCode, String browserUrl, long expiresIn, long interval) {
        @Override public String toString() { return "Cloud device authorization"; }
    }

    enum ApprovalStatus { WAITING, RETRYING_CONNECTION }

    record Session(String token, Instant expiresAt) {
        Session {
            if (!token.matches("iiia_[0-9a-f]{64}")) throw new IllegalArgumentException("Invalid app session.");
        }

        boolean expired() { return !Instant.now().isBefore(expiresAt); }

        @Override public String toString() { return "Cloud session"; }
    }

    record Team(String id, String name, String slug) {
        boolean hasDashboardPath() {
            return slug.length() <= 40 && slug.matches("[a-z0-9]+(?:-[a-z0-9]+)*");
        }

        String createComputerUrl() {
            return hasDashboardPath() ? DASHBOARD + slug + "/computers/new" : DASHBOARD;
        }
    }

    record Computer(String teamId, String id, String name, String engineUrl, String state, boolean canOpen) {
        boolean selectable() { return canOpen && "running".equals(state); }
    }

    static final class Failure extends IOException {
        final String code;
        final int status;

        Failure(String code, int status) {
            super(message(code, status));
            this.code = code;
            this.status = status;
        }

        boolean signedOut() { return status == 401; }

        private static String message(String code, int status) {
            return switch (code) {
                case "DEVICE_CODE_EXPIRED" -> "Get a new code to sign in to iii Cloud.";
                case "ACCOUNT_BLOCKED" -> "This account cannot sign in to iii Cloud.";
                case "INVALID_RESPONSE" -> "iii Cloud returned an unexpected response.";
                default -> status == 401 ? "Sign in to iii Cloud again."
                        : status == 403 ? "You do not have access to this iii Cloud resource."
                        : "Could not reach iii Cloud. Try again.";
            };
        }
    }

    DeviceCode startSignIn() throws Exception {
        JSONObject reply = post("auth/device", new JSONObject()
                .put("name", "Soletrando for Android").put("platform", "android"));
        String secret = reply.getString("device_code");
        String code = reply.getString("user_code");
        long expires = reply.getLong("expires_in");
        long interval = reply.getLong("interval");
        String browser = verificationUrl(reply.optString("verification_uri_complete"));
        if (browser == null) browser = verificationUrl(reply.getString("verification_uri"));
        if (secret.isBlank() || secret.length() > 128 || !code.matches("[A-Z0-9]{4}-[A-Z0-9]{4}")
                || expires <= 0 || interval <= 0 || browser == null) {
            throw new Failure("INVALID_RESPONSE", 0);
        }
        return new DeviceCode(secret, code, browser, Math.min(expires, 3600), interval);
    }

    Session awaitApproval(DeviceCode device, Consumer<ApprovalStatus> statusChanged) throws Exception {
        long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(device.expiresIn());
        long interval = Math.min(device.interval(), 3600);
        long delay = interval;
        ApprovalStatus status = ApprovalStatus.WAITING;
        while (true) {
            long remaining = deadline - System.nanoTime();
            if (remaining <= 0) throw new Failure("DEVICE_CODE_EXPIRED", 0);
            TimeUnit.NANOSECONDS.sleep(Math.min(remaining, TimeUnit.SECONDS.toNanos(delay)));
            if (deadline - System.nanoTime() <= 0) throw new Failure("DEVICE_CODE_EXPIRED", 0);
            try {
                Call poll = http.newCall(postRequest("auth/device/token", new JSONObject().put("device_code", device.secret())));
                poll.timeout().deadlineNanoTime(deadline);
                JSONObject reply = request(poll);
                Session session = new Session(reply.getString("token"), Instant.parse(reply.getString("expires_at")));
                if (session.expired()) throw new Failure("DEVICE_CODE_EXPIRED", 0);
                return session;
            } catch (Failure error) {
                if (error.status == 429) interval = Math.min(interval + 5, 3600);
                else if (!"AUTHORIZATION_PENDING".equals(error.code)) throw error;
                delay = interval;
                if (status != ApprovalStatus.WAITING) {
                    status = ApprovalStatus.WAITING;
                    statusChanged.accept(status);
                }
            } catch (IOException error) {
                if (Thread.currentThread().isInterrupted()) throw new InterruptedException();
                if (deadline - System.nanoTime() <= 0) throw new Failure("DEVICE_CODE_EXPIRED", 0);
                if (error instanceof SSLHandshakeException || error instanceof SSLPeerUnverifiedException
                        || error instanceof ProtocolException) throw error;
                // Keep the original code when a network failure prevents a poll.
                delay = Math.max(interval, Math.min(delay * 2, MAX_RECONNECT_DELAY_SECONDS));
                if (status != ApprovalStatus.RETRYING_CONNECTION) {
                    status = ApprovalStatus.RETRYING_CONNECTION;
                    statusChanged.accept(status);
                }
            }
        }
    }

    List<Team> teams(Session session) throws Exception {
        JSONArray values = get("me", session).getJSONArray("teams");
        List<Team> teams = new ArrayList<>();
        for (int i = 0; i < values.length(); i++) {
            JSONObject item = values.getJSONObject(i);
            String id = item.getString("id");
            if (id.matches("[0-9a-fA-F-]{36}")) {
                teams.add(new Team(id, item.getString("name"), item.optString("slug")));
            }
        }
        return List.copyOf(teams);
    }

    List<Computer> computers(Session session, Team team) throws Exception {
        if (!team.id().matches("[0-9a-fA-F-]{36}")) throw new Failure("INVALID_RESPONSE", 0);
        JSONArray values = get("teams/" + team.id() + "/computers", session).getJSONArray("computers");
        List<Computer> computers = new ArrayList<>();
        for (int i = 0; i < values.length(); i++) {
            JSONObject item = values.getJSONObject(i);
            String engineUrl = item.optString("engine_url");
            if (engineAddress(engineUrl) == null) continue;
            JSONObject permissions = item.optJSONObject("can");
            computers.add(new Computer(team.id(), item.getString("id"), item.getString("name"),
                    engineUrl, item.getString("state"), permissions != null && permissions.optBoolean("open")));
        }
        return List.copyOf(computers);
    }

    static HttpUrl engineAddress(String value) {
        if (!value.startsWith("wss://")) return null;
        HttpUrl url = HttpUrl.parse("https://" + value.substring(6));
        return url != null && url.host().endsWith(".iii.cloud") && url.port() == 443
                && "/_iii/ws".equals(url.encodedPath()) && url.query() == null
                && url.fragment() == null && url.encodedUsername().isEmpty() && url.encodedPassword().isEmpty()
                ? url : null;
    }

    private static String verificationUrl(String value) {
        HttpUrl url = HttpUrl.parse(value);
        return url != null && url.isHttps() && "cloud.iii.dev".equals(url.host()) && url.port() == 443
                && "/device".equals(url.encodedPath()) && url.fragment() == null
                && url.encodedUsername().isEmpty() && url.encodedPassword().isEmpty() ? url.toString() : null;
    }

    private JSONObject get(String route, Session session) throws IOException, JSONException {
        if (session.expired()) throw new Failure("SIGN_IN_REQUIRED", 401);
        return request(new Request.Builder().url(api.resolve(route))
                .header("Authorization", "Bearer " + session.token()).build());
    }

    private JSONObject post(String route, JSONObject body) throws IOException, JSONException {
        return request(postRequest(route, body));
    }

    private Request postRequest(String route, JSONObject body) {
        return new Request.Builder().url(api.resolve(route))
                .post(RequestBody.create(body.toString(), JSON)).build();
    }

    private JSONObject request(Request request) throws IOException, JSONException {
        return request(http.newCall(request));
    }

    private JSONObject request(Call call) throws IOException, JSONException {
        try (Response response = call.execute()) {
            String data = response.body() == null ? "" : response.body().string();
            if (response.isSuccessful()) return new JSONObject(data);
            String code = "";
            try {
                code = new JSONObject(data).optString("code");
            } catch (JSONException ignored) {
                // The gateway can also return a plain HTTP error.
            }
            throw new Failure(code, response.code());
        }
    }
}
