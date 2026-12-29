package org.leafy.app;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Word of an MMS comes with another permission than an SMS. */
public final class Pushes extends BroadcastReceiver {
    @Override public void onReceive(Context c, Intent i) { Mms.pushed(c, i.getByteArrayExtra("data")); }
}
