package dev.soletrando.android;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;

import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.KeyStore;
import java.time.Instant;
import java.util.Base64;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

final class CloudSessionStore {
    private static final String KEY = "soletrando-iii-cloud";
    private static final String STORE = "AndroidKeyStore";
    private static final String CIPHER = "AES/GCM/NoPadding";
    private final SharedPreferences storage;

    CloudSessionStore(Context context) {
        storage = context.getSharedPreferences("iii_cloud_session", Context.MODE_PRIVATE);
    }

    CloudClient.Session load() {
        String value = storage.getString("session", "");
        if (value.isEmpty()) return null;
        try {
            String[] parts = value.split("\\|", 3);
            Instant expiresAt = Instant.parse(parts[0]);
            if (!Instant.now().isBefore(expiresAt)) return null;
            Cipher cipher = Cipher.getInstance(CIPHER);
            cipher.init(Cipher.DECRYPT_MODE, key(false), new GCMParameterSpec(128, Base64.getDecoder().decode(parts[1])));
            cipher.updateAAD(parts[0].getBytes(StandardCharsets.UTF_8));
            String token = new String(cipher.doFinal(Base64.getDecoder().decode(parts[2])), StandardCharsets.UTF_8);
            return new CloudClient.Session(token, expiresAt);
        } catch (Exception invalid) {
            return null;
        }
    }

    void save(CloudClient.Session session) throws Exception {
        Cipher cipher = Cipher.getInstance(CIPHER);
        cipher.init(Cipher.ENCRYPT_MODE, key(true));
        String expiresAt = session.expiresAt().toString();
        cipher.updateAAD(expiresAt.getBytes(StandardCharsets.UTF_8));
        byte[] encrypted = cipher.doFinal(session.token().getBytes(StandardCharsets.UTF_8));
        String value = expiresAt + "|" + Base64.getEncoder().encodeToString(cipher.getIV()) + "|"
                + Base64.getEncoder().encodeToString(encrypted);
        storage.edit().putString("session", value).apply();
    }

    void clear() { storage.edit().remove("session").apply(); }

    private static synchronized SecretKey key(boolean create) throws Exception {
        KeyStore keystore = KeyStore.getInstance(STORE);
        keystore.load(null);
        if (keystore.getKey(KEY, null) instanceof SecretKey existing) return existing;
        if (!create) throw new GeneralSecurityException("Missing cloud credential key.");
        KeyGenerator generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE);
        generator.init(new KeyGenParameterSpec.Builder(KEY, KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build());
        return generator.generateKey();
    }
}
