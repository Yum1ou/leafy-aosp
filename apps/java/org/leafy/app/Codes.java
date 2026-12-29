package org.leafy.app;

import android.content.Intent;
import android.net.Uri;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.KeyStore;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/** The authenticator's Android half: the secrets lie encrypted with a key that never leaves the phone's chip. */
final class Codes extends Part {
    private String out;

    @Override void shown(boolean on) { a.tell(on ? "shown\n" : "hidden\n"); }

    @Override
    void under(android.widget.FrameLayout root) {
        // Not in screenshots, not among the recent apps.
        a.getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE);
    }

    @Override
    String start(Intent i) {
        Uri u = i.getData();
        return u != null && String.valueOf(u.getScheme()).startsWith("otpauth") ? "add " + u : null;
    }

    private File file() { return new File(a.getFilesDir(), "codes"); }

    private static SecretKey key() throws Exception {
        KeyStore s = KeyStore.getInstance("AndroidKeyStore");
        s.load(null);
        if (s.getKey("codes", null) instanceof SecretKey k) return k;
        KeyGenerator g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        g.init(new KeyGenParameterSpec.Builder("codes", KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT).setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build());
        return g.generateKey();
    }

    @Override
    String ask(String verb, String arg) throws Exception {
        switch (verb) {
            case "load": {
                if (!file().exists()) return "";
                try {
                    byte[] all = Files.readAllBytes(file().toPath());
                    Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
                    c.init(Cipher.DECRYPT_MODE, key(), new GCMParameterSpec(128, all, 0, 12));
                    return new String(c.doFinal(all, 12, all.length - 12), StandardCharsets.UTF_8);
                } catch (Exception e) {
                    // The key is gone: what is left is kept aside, never written over.
                    file().renameTo(new File(a.getFilesDir(), "codes.unreadable"));
                    return "!";
                }
            }
            case "mac": {
                // algorithm, secret, count → the digest.
                String[] p = arg.split("\n");
                javax.crypto.Mac m = javax.crypto.Mac.getInstance("Hmac" + p[0]);
                m.init(new javax.crypto.spec.SecretKeySpec(java.util.HexFormat.of().parseHex(p[1]), "RAW"));
                return java.util.HexFormat.of().formatHex(m.doFinal(java.nio.ByteBuffer.allocate(8).putLong(Long.parseLong(p[2])).array()));
            }
            case "aegis": {
                // Aegis' own file, not an encrypted one, as addresses.
                StringBuilder b = new StringBuilder();
                org.json.JSONObject db = new org.json.JSONObject(arg).optJSONObject("db");
                org.json.JSONArray all = db == null ? new org.json.JSONArray() : db.getJSONArray("entries");
                for (int i = 0; i < all.length(); i++) {
                    org.json.JSONObject e = all.getJSONObject(i), n = e.getJSONObject("info");
                    if (!e.getString("type").matches("totp|hotp")) continue;
                    String who = e.optString("issuer");
                    b.append("otpauth://").append(e.getString("type")).append('/').append(Uri.encode((who.isEmpty() ? "" : who + ":") + e.optString("name"))).append("?secret=").append(n.getString("secret"))
                        .append("&issuer=").append(Uri.encode(who)).append("&algorithm=").append(n.optString("algo", "SHA1")).append("&digits=").append(n.optInt("digits", 6))
                        .append("&period=").append(n.optInt("period", 30)).append("&counter=").append(n.optLong("counter")).append('\n');
                }
                return b.toString();
            }
            case "export": {
                out = arg;
                a.runOnUiThread(() -> a.startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("text/plain").putExtra(Intent.EXTRA_TITLE, say("Codes copy.txt", "Kopia kodów.txt")), 13));
                return "";
            }
            case "save": {
                Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
                c.init(Cipher.ENCRYPT_MODE, key());
                byte[] body = c.doFinal(arg.getBytes(StandardCharsets.UTF_8)), out = new byte[12 + body.length];
                System.arraycopy(c.getIV(), 0, out, 0, 12);
                System.arraycopy(body, 0, out, 12, body.length);
                File part = new File(a.getFilesDir(), "codes.new");
                Files.write(part.toPath(), out);
                return part.renameTo(file()) ? "1" : "";
            }
            case "copy": {
                android.content.ClipData d = android.content.ClipData.newPlainText("", arg);
                android.os.PersistableBundle e = new android.os.PersistableBundle();
                e.putBoolean(android.content.ClipDescription.EXTRA_IS_SENSITIVE, true);
                d.getDescription().setExtras(e);
                a.runOnUiThread(() -> a.getSystemService(android.content.ClipboardManager.class).setPrimaryClip(d));
                return "";
            }
            case "scan": {
                Intent i = new Intent("com.google.zxing.client.android.SCAN").addCategory(Intent.CATEGORY_DEFAULT);
                if (a.getPackageManager().resolveActivity(i.setPackage("org.leafy.camera"), 0) == null) i.setPackage(null);
                a.runOnUiThread(() -> { try { a.startActivityForResult(i, 11); } catch (RuntimeException e) { a.tell("trouble\n"); } });
                return "";
            }
            case "picture": a.runOnUiThread(() -> a.startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), 12)); return "";
            case "lock": {
                if (!a.getSystemService(android.app.KeyguardManager.class).isDeviceSecure()) return "open";
                a.runOnUiThread(() -> new android.hardware.biometrics.BiometricPrompt.Builder(a).setTitle(say("Codes", "Kody"))
                    .setAllowedAuthenticators(android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_WEAK | android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL).build()
                    .authenticate(new android.os.CancellationSignal(), a.getMainExecutor(), new android.hardware.biometrics.BiometricPrompt.AuthenticationCallback() {
                        @Override public void onAuthenticationSucceeded(android.hardware.biometrics.BiometricPrompt.AuthenticationResult r) { a.tell("open_up\n"); }
                    }));
                return "";
            }
            default: return "";
        }
    }

    @Override
    void result(int code, Intent data) {
        if (data == null) return;
        if (code == 11 && data.getStringExtra("SCAN_RESULT") != null) a.tell("open\nadd " + data.getStringExtra("SCAN_RESULT"));
        if (code == 13 && data.getData() != null && out != null) {
            try (java.io.OutputStream o = a.getContentResolver().openOutputStream(data.getData())) { o.write(out.getBytes(StandardCharsets.UTF_8)); } catch (java.io.IOException e) { android.util.Log.w("leafy", String.valueOf(e)); }
            out = null;
        }
        // A picture with a code, or a file another app wrote.
        if (code == 12 && data.getData() != null) new Thread(() -> {
            try (java.io.InputStream in = a.getContentResolver().openInputStream(data.getData())) {
                byte[] all = in.readNBytes(24_000_000);
                String text;
                try {
                    text = Qr.read(android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(java.nio.ByteBuffer.wrap(all)), (d, i, s) -> {
                        int big = Math.max(i.getSize().getWidth(), i.getSize().getHeight());
                        if (big > 1600) d.setTargetSize(Math.max(1, i.getSize().getWidth() * 1600 / big), Math.max(1, i.getSize().getHeight() * 1600 / big));
                        d.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE);
                    }));
                } catch (java.io.IOException e) {
                    text = new String(all, StandardCharsets.UTF_8);
                }
                a.tell(text == null ? "trouble\n" : "open\nadd " + text);
            } catch (Exception e) {
                a.tell("trouble\n");
            }
        }).start();
    }
}
