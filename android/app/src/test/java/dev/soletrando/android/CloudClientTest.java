package dev.soletrando.android;

import static org.junit.Assert.*;

import java.net.UnknownHostException;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

import okhttp3.OkHttpClient;
import okhttp3.mockwebserver.MockResponse;
import okhttp3.mockwebserver.MockWebServer;
import okhttp3.mockwebserver.RecordedRequest;
import org.json.JSONObject;
import org.junit.Test;

public final class CloudClientTest {
    private static final String TOKEN = "iiia_" + "a".repeat(64);
    private static final String TEAM = "12345678-0123-4123-8123-123456789abc";
    private static final String ENGINE = "wss://example.iii.cloud/_iii/ws";

    @Test public void browserApprovalAndComputerAccess() throws Exception {
        try (MockWebServer server = new MockWebServer()) {
            server.enqueue(reply(200, """
                {"device_code":"private-device-code","user_code":"QWRT-7KX2",
                 "verification_uri":"https://cloud.iii.dev/device",
                 "verification_uri_complete":"https://cloud.iii.dev/device?code=QWRT-7KX2",
                 "expires_in":30,"interval":1}
                """));
            server.enqueue(reply(400, "{\"code\":\"AUTHORIZATION_PENDING\"}"));
            server.enqueue(reply(200, new JSONObject().put("token", TOKEN)
                    .put("expires_at", Instant.now().plusSeconds(60).toString()).toString()));
            server.enqueue(reply(200, """
                {"teams":[{"id":"%s","name":"Work","slug":"my-team"}]}
                """.formatted(TEAM)));
            server.enqueue(reply(200, """
                {"computers":[
                  {"id":"1","name":"Available","state":"running","engine_url":"%s","can":{"open":true}},
                  {"id":"2","name":"Stopped","state":"stopped","engine_url":"%s","can":{"open":true}},
                  {"id":"3","name":"Not shared","state":"running","engine_url":"%s","can":{"open":false}},
                  {"id":"4","name":"Invalid route","state":"running","engine_url":"wss://elsewhere.test/_iii/ws","can":{"open":true}}
                ]}
                """.formatted(ENGINE, ENGINE, ENGINE)));

            CloudClient cloud = new CloudClient(new OkHttpClient(), server.url("/api/v1/"));
            CloudClient.DeviceCode device = cloud.startSignIn();
            assertEquals("QWRT-7KX2", device.userCode());
            assertEquals("https://cloud.iii.dev/device?code=QWRT-7KX2", device.browserUrl());
            assertFalse(device.toString().contains("private-device-code"));
            CloudClient.Session session = cloud.awaitApproval(device, ignored -> {});
            var teams = cloud.teams(session);
            assertEquals("Work", teams.get(0).name());
            assertEquals("https://cloud.iii.dev/my-team/computers/new", teams.get(0).createComputerUrl());
            var computers = cloud.computers(session, teams.get(0));
            assertEquals(3, computers.size());
            assertEquals(1, computers.stream().filter(CloudClient.Computer::selectable).count());

            RecordedRequest start = take(server, "/auth/device", null);
            assertEquals("android", new JSONObject(start.getBody().readUtf8()).getString("platform"));
            for (int i = 0; i < 2; i++) {
                var poll = take(server, "/auth/device/token", null);
                assertEquals("private-device-code", new JSONObject(poll.getBody().readUtf8()).getString("device_code"));
            }
            take(server, "/me", "Bearer " + TOKEN);
            take(server, "/teams/" + TEAM + "/computers", "Bearer " + TOKEN);

            var cloudRequest = EngineClient.connectionRequest(EngineClient.Endpoint.cloud(computers.get(0), session));
            assertEquals("Bearer " + TOKEN, cloudRequest.header("Authorization"));
            assertEquals("/_iii/ws", cloudRequest.url().encodedPath());
            var manualRequest = EngineClient.connectionRequest(EngineClient.Endpoint.parse("example.iii.cloud", "49134"));
            assertNull(manualRequest.header("Authorization"));
            assertNull(cloudRequest.url().query());
            assertFalse(session.toString().contains(TOKEN));
        }
    }

    @Test public void invalidTeamSlugFallsBackToTheDashboard() {
        for (String slug : new String[]{"", "../account", "/redirect", "https://example.net", "invalid?query"}) {
            var team = new CloudClient.Team(TEAM, "Work", slug);
            assertFalse(team.hasDashboardPath());
            assertEquals("https://cloud.iii.dev/", team.createComputerUrl());
        }
    }

    @Test public void doesNotTrustAnUnrelatedWebSocketOrBrowserUrl() throws Exception {
        assertNotNull(CloudClient.engineAddress(ENGINE));
        for (String url : new String[]{"ws://example.iii.cloud/_iii/ws",
                "wss://example.iii.cloud.evil.test/_iii/ws", "wss://example.iii.cloud@evil.test/_iii/ws",
                "wss://a@x.iii.cloud/_iii/ws", "wss://example.iii.cloud:444/_iii/ws",
                "wss://example.iii.cloud/_iii/ws?token=value", "wss://example.iii.cloud/"}) {
            assertNull(url, CloudClient.engineAddress(url));
        }
        try (MockWebServer server = new MockWebServer()) {
            String unsafe = "https://cloud.iii.dev.evil.test/device";
            server.enqueue(reply(200, """
                {"device_code":"test","user_code":"QWRT-7KX2","expires_in":30,"interval":1,
                 "verification_uri":"%s","verification_uri_complete":"%s"}
                """.formatted(unsafe, unsafe)));
            var cloud = new CloudClient(new OkHttpClient(), server.url("/api/v1/"));
            assertEquals("INVALID_RESPONSE", assertThrows(CloudClient.Failure.class, cloud::startSignIn).code);
        }
    }

    @Test public void expiredApprovalAndExpiredSessionCannotOpenComputer() throws Exception {
        try (MockWebServer server = new MockWebServer()) {
            server.enqueue(reply(400, "{\"code\":\"DEVICE_CODE_EXPIRED\"}"));
            var cloud = new CloudClient(new OkHttpClient(), server.url("/api/v1/"));
            var device = new CloudClient.DeviceCode("test", "QWRT-7KX2", "https://cloud.iii.dev/device", 10, 1);
            assertEquals("DEVICE_CODE_EXPIRED",
                    assertThrows(CloudClient.Failure.class, () -> cloud.awaitApproval(device, ignored -> {})).code);
        }
        var expired = new CloudClient.Session(TOKEN, Instant.now().minusSeconds(1));
        var computer = new CloudClient.Computer(TEAM, "1", "Example", ENGINE, "running", true);
        assertThrows(CloudClient.Failure.class,
                () -> EngineClient.connectionRequest(EngineClient.Endpoint.cloud(computer, expired)));
    }

    @Test public void dnsFailureKeepsTheSameCodeUntilApprovalSucceeds() throws Exception {
        try (MockWebServer server = new MockWebServer()) {
            server.enqueue(reply(200, """
                {"device_code":"original-code","user_code":"QWRT-7KX2",
                 "verification_uri":"https://cloud.iii.dev/device","expires_in":30,"interval":1}
                """));
            server.enqueue(reply(400, "{\"code\":\"AUTHORIZATION_PENDING\"}"));
            server.enqueue(reply(200, new JSONObject().put("token", TOKEN)
                    .put("expires_at", Instant.now().plusSeconds(60).toString()).toString()));
            AtomicInteger polls = new AtomicInteger();
            OkHttpClient client = new OkHttpClient.Builder().addInterceptor(chain -> {
                if (chain.request().url().encodedPath().endsWith("/auth/device/token")
                        && polls.incrementAndGet() == 1) {
                    throw new UnknownHostException("simulated DNS interruption");
                }
                return chain.proceed(chain.request());
            }).build();
            var cloud = new CloudClient(client, server.url("/api/v1/"));
            var device = cloud.startSignIn();
            List<CloudClient.ApprovalStatus> updates = new ArrayList<>();
            assertEquals(TOKEN, cloud.awaitApproval(device, updates::add).token());
            assertEquals(List.of(CloudClient.ApprovalStatus.RETRYING_CONNECTION,
                    CloudClient.ApprovalStatus.WAITING), updates);
            assertEquals(3, polls.get());
            take(server, "/auth/device", null);
            for (int i = 0; i < 2; i++) {
                var sent = take(server, "/auth/device/token", null);
                assertEquals("original-code", new JSONObject(sent.getBody().readUtf8()).getString("device_code"));
            }
            assertEquals("The app must not request a replacement device code", 3, server.getRequestCount());
        }
    }

    @Test public void dnsRetriesStopWhenTheDeviceCodeExpires() throws Exception {
        try (MockWebServer server = new MockWebServer()) {
            AtomicInteger polls = new AtomicInteger();
            OkHttpClient client = new OkHttpClient.Builder().addInterceptor(chain -> {
                polls.incrementAndGet();
                throw new UnknownHostException("simulated persistent DNS interruption");
            }).build();
            var cloud = new CloudClient(client, server.url("/api/v1/"));
            var device = new CloudClient.DeviceCode("test", "QWRT-7KX2", "https://cloud.iii.dev/device", 2, 1);
            List<CloudClient.ApprovalStatus> updates = new ArrayList<>();
            assertEquals("DEVICE_CODE_EXPIRED",
                    assertThrows(CloudClient.Failure.class, () -> cloud.awaitApproval(device, updates::add)).code);
            assertEquals(List.of(CloudClient.ApprovalStatus.RETRYING_CONNECTION), updates);
            assertEquals(1, polls.get());
        }
    }

    @Test public void rejectedApprovalIsNotRetried() throws Exception {
        try (MockWebServer server = new MockWebServer()) {
            server.enqueue(reply(403, "{\"code\":\"ACCOUNT_BLOCKED\"}"));
            var cloud = new CloudClient(new OkHttpClient(), server.url("/api/v1/"));
            var device = new CloudClient.DeviceCode("test", "QWRT-7KX2", "https://cloud.iii.dev/device", 10, 1);
            assertEquals("ACCOUNT_BLOCKED",
                    assertThrows(CloudClient.Failure.class, () -> cloud.awaitApproval(device, ignored -> {})).code);
            assertEquals(1, server.getRequestCount());
        }
    }

    private static MockResponse reply(int status, String body) {
        return new MockResponse().setResponseCode(status).setHeader("Content-Type", "application/json").setBody(body);
    }

    private static RecordedRequest take(MockWebServer server, String path, String authorization) throws Exception {
        RecordedRequest request = server.takeRequest(2, TimeUnit.SECONDS);
        assertNotNull(request);
        assertEquals("/api/v1" + path, request.getPath());
        assertEquals(authorization, request.getHeader("Authorization"));
        return request;
    }
}
