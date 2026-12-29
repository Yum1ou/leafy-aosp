package org.leafy.settings;

import android.app.Activity;
import android.content.Intent;
import android.content.IntentSender;
import android.hardware.biometrics.BiometricManager.Authenticators;
import android.hardware.biometrics.BiometricPrompt;
import android.os.Bundle;
import android.os.CancellationSignal;

/** Stands before a locked app: the finger, the face or the phone's PIN. */
public final class Lock extends Activity {
    private CancellationSignal stop;
    private boolean asking, front, done;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        // (Back is not a way into the app under it.)
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::away);
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        setIntent(i);
    }

    @Override
    protected void onResume() {
        super.onResume();
        front = true;
        ask();
    }

    @Override
    protected void onPause() {
        super.onPause();
        front = false;
    }

    @Override
    public void onWindowFocusChanged(boolean has) {
        super.onWindowFocusChanged(has);
        if (has) ask();
    }

    /** Only when it really stands in front: one started just to be replaced would leave its question behind. */
    private void ask() {
        if (asking || !front || !hasWindowFocus() || isFinishing()) return;
        String app = getIntent().getStringExtra("app");
        if (app == null) { finish(); return; }
        CharSequence name = app;
        try {
            var p = getPackageManager();
            name = p.getApplicationInfo(app, 0).loadLabel(p);
        } catch (android.content.pm.PackageManager.NameNotFoundException e) {
            // Its own name will do.
        }
        boolean pl = java.util.Locale.getDefault().getLanguage().equals("pl");
        asking = true;
        stop = new CancellationSignal();
        new BiometricPrompt.Builder(this).setTitle(name).setSubtitle(pl ? "Ta aplikacja jest zablokowana" : "This app is locked")
            .setAllowedAuthenticators(Authenticators.BIOMETRIC_WEAK | Authenticators.DEVICE_CREDENTIAL).setConfirmationRequired(false).build()
            .authenticate(stop, getMainExecutor(), new BiometricPrompt.AuthenticationCallback() {
                @Override public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult r) {
                    done = true;
                    sendBroadcast(new Intent("org.leafy.UNLOCKED").setPackage("android").putExtra("app", app)
                        .putExtra("to", getIntent().getParcelableExtra("to", IntentSender.class)).putExtra("task", getIntent().getIntExtra("task", -1)));
                    finishAndRemoveTask();
                }

                @Override public void onAuthenticationError(int code, CharSequence text) {
                    asking = false;
                    if (!isFinishing()) away();
                }
            });
    }

    @Override
    protected void onStop() {
        super.onStop();
        if (stop != null && !done) stop.cancel();
        if (stop != null && !isFinishing()) finishAndRemoveTask();
    }

    private void away() {
        startActivity(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        finishAndRemoveTask();
    }
}
