package org.leafy.app;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.provider.AlarmClock;
import android.widget.Toast;
import java.util.ArrayList;
import java.util.Calendar;

/** Alarms and timers that other apps ask for; without all they need, the Clock opens instead. */
public final class SetClock extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        Intent i = getIntent();
        String name = i.getStringExtra(AlarmClock.EXTRA_MESSAGE), set = null, said = "";
        name = name == null ? "" : name.replaceAll("[\t\n]", " ");
        boolean pl = java.util.Locale.getDefault().getLanguage().equals("pl");
        if (AlarmClock.ACTION_SET_TIMER.equals(i.getAction())) {
            int s = i.getIntExtra(AlarmClock.EXTRA_LENGTH, 0);
            if (s > 0 && s <= 86400) {
                set = "timer\t" + s + "\t" + name;
                said = (pl ? "Minutnik: " : "Timer: ") + android.text.format.DateUtils.formatElapsedTime(s);
            }
        } else {
            int h = i.getIntExtra(AlarmClock.EXTRA_HOUR, -1), m = i.getIntExtra(AlarmClock.EXTRA_MINUTES, 0), days = 0;
            if (h >= 0 && h < 24 && m >= 0 && m < 60) {
                ArrayList<Integer> on = i.getIntegerArrayListExtra(AlarmClock.EXTRA_DAYS);
                if (on != null) for (int d : on) if (d >= 1 && d <= 7) days |= 1 << d - 1;
                set = "alarm\t" + (h * 60 + m) + "\t" + days + "\t" + name;
                Calendar c = Calendar.getInstance();
                c.set(Calendar.HOUR_OF_DAY, h);
                c.set(Calendar.MINUTE, m);
                said = (pl ? "Budzik: " : "Alarm: ") + android.text.format.DateFormat.getTimeFormat(this).format(c.getTime());
            }
        }
        if (set != null) {
            Alarms.set(this, set);
            Toast.makeText(this, said, Toast.LENGTH_SHORT).show();
        }
        if (set == null || !i.getBooleanExtra(AlarmClock.EXTRA_SKIP_UI, false)) startActivity(new Intent(this, MainActivity.class));
        finish();
    }
}
