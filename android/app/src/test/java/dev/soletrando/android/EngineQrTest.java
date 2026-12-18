package dev.soletrando.android;

import org.junit.Test;

import static org.junit.Assert.*;

public class EngineQrTest {
    @Test public void readsDesktopCodes() {
        var lan = EngineClient.Endpoint.fromQr("soletrando:engine:v1:ws://192.168.1.5:49134/");
        assertEquals("ws://192.168.1.5", lan.address());
        assertEquals(49134, lan.port());
        var tls = EngineClient.Endpoint.fromQr("soletrando:engine:v1:wss://voice.example/");
        assertEquals("wss://voice.example", tls.address());
        assertEquals(443, tls.port());
        assertTrue(tls.url().isHttps());
        var ipv6 = EngineClient.Endpoint.fromQr("soletrando:engine:v1:wss://[2001:db8::1]:9443/");
        assertEquals("2001:db8::1", ipv6.url().host());
        assertEquals(9443, ipv6.port());
    }

    @Test public void rejectsOtherCodesAndExtraUrlFields() {
        for (String code : new String[]{null, "https://voice.example/", "soletrando:engine:v2:ws://voice.example/",
                "soletrando:engine:v1:https://voice.example/", "soletrando:engine:v1:ws://user@voice.example/",
                "soletrando:engine:v1:ws://voice.example/?token=abc", "soletrando:engine:v1:ws://voice.example/#x",
                "soletrando:engine:v1:ws://voice.example/path", "soletrando:engine:v1:ws://voice.example:0/"}) {
            assertThrows(IllegalArgumentException.class, () -> EngineClient.Endpoint.fromQr(code));
        }
    }
}
