package org.leafy.app;

import android.content.Intent;
import android.speech.tts.TextToSpeech;
import java.net.URLEncoder;
import java.util.Locale;
import org.json.JSONObject;

/** The translator's Android half: the service on the network and the voice. */
final class Tongues extends Part {
    private TextToSpeech voice;

    @Override
    String start(Intent i) {
        CharSequence t = i.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT);
        if (t == null) t = i.getCharSequenceExtra(Intent.EXTRA_TEXT);
        return t == null ? null : "text " + t;
    }

    @Override void stop() { if (voice != null) voice.shutdown(); }

    @Override
    String ask(String verb, String arg) throws Exception {
        String[] p = arg.split("\n", 3);
        switch (verb) {
            // from, to, text → "1\n" and the text, or "0\n" and what went wrong.
            case "translate": {
                String r = get("https://api.mymemory.translated.net/get?langpair=" + URLEncoder.encode(p[0] + "|" + p[1], "UTF-8") + "&q=" + URLEncoder.encode(p[2], "UTF-8"));
                if (!r.startsWith("200\n")) return "0\n" + r.lines().findFirst().orElse("");
                JSONObject o = new JSONObject(r.substring(4));
                if (o.optInt("responseStatus") != 200) return "0\n" + o.optString("responseDetails");
                return "1\n" + android.text.Html.fromHtml(o.getJSONObject("responseData").getString("translatedText"), 0).toString().trim();
            }
            case "tongue": {
                // Which language a text is in, worked out on the phone.
                android.view.textclassifier.TextClassifier c = a.getSystemService(android.view.textclassifier.TextClassificationManager.class).getTextClassifier();
                android.view.textclassifier.TextLanguage l = c.detectLanguage(new android.view.textclassifier.TextLanguage.Request.Builder(arg).build());
                return l.getLocaleHypothesisCount() == 0 ? "" : l.getLocale(0).getLanguage();
            }
            case "say": {
                a.runOnUiThread(() -> {
                    if (voice != null) { talk(p[0], p[1]); return; }
                    voice = new TextToSpeech(a, s -> { if (s == TextToSpeech.SUCCESS) talk(p[0], p[1]); else { voice = null; a.tell("mute\n"); } });
                });
                return "";
            }
            default: return "";
        }
    }

    private void talk(String lang, String text) {
        if (voice.setLanguage(Locale.forLanguageTag(lang)) < 0) a.tell("mute\n");
        else voice.speak(text, TextToSpeech.QUEUE_FLUSH, null, "t");
    }
}
