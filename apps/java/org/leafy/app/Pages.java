package org.leafy.app;

import android.content.Context;
import android.webkit.WebView;

/** How pages of the web look in Leafy: thin grounds that let the glass through, controls as in Material 3. */
final class Pages {
    private Pages() {}

    /** @param darkened whether light pages are turned dark by the WebView itself */
    static void dress(WebView v, boolean thin, boolean styled, boolean darkened) {
        if (!thin && !styled) return;
        Context c = v.getContext();
        boolean night = (c.getResources().getConfiguration().uiMode & 48) == 32;
        v.evaluateJavascript(SCRIPT.replace("{THIN}", String.valueOf(thin)).replace("{STYLED}", String.valueOf(styled)).replace("{NIGHT}", String.valueOf(night)).replace("{DARKENED}", String.valueOf(night && darkened))
            .replace("{SHEET}", styled ? sheet(c, night) : ""), null);
    }

    private static String hex(Context c, int id) { return String.format("#%06x", c.getColor(id) & 0xffffff); }

    private static String sheet(Context c, boolean night) {
        String main = hex(c, night ? android.R.color.system_accent1_200 : android.R.color.system_accent1_600), onMain = hex(c, night ? android.R.color.system_accent1_800 : android.R.color.system_accent1_0);
        String tone = hex(c, night ? android.R.color.system_accent2_700 : android.R.color.system_accent2_100), onTone = hex(c, night ? android.R.color.system_accent2_100 : android.R.color.system_accent2_900);
        String field = hex(c, night ? android.R.color.system_neutral1_800 : android.R.color.system_neutral1_100), ink = hex(c, night ? android.R.color.system_neutral1_100 : android.R.color.system_neutral1_900);
        String line = hex(c, night ? android.R.color.system_neutral2_600 : android.R.color.system_neutral2_300);
        return SHEET.replace("MAIN", main).replace("ONM", onMain).replace("TONE", tone).replace("ONT", onTone).replace("FIELD", field).replace("INK", ink).replace("LINE", line).replace("MODE", night ? "dark" : "only light");
    }

    /** `color-scheme` on what we paint: the WebView does not darken it a second time. */
    private static final String SHEET = """
        :root{accent-color:MAIN;scrollbar-color:LINE transparent;scrollbar-width:thin}
        ::selection{background:MAIN;color:ONM}
        [data-leafy=main]{color-scheme:MODE!important;background:MAIN!important;color:ONM!important;border-color:transparent!important;box-shadow:none!important}
        [data-leafy=tone]{color-scheme:MODE!important;background:TONE!important;color:ONT!important;border-color:transparent!important;box-shadow:none!important}
        [data-leafy=line]{color-scheme:MODE!important;border-radius:999px!important;border-color:LINE!important;color:MAIN!important}
        [data-leafy=main],[data-leafy=tone]{border-radius:999px!important;transition:border-radius .25s cubic-bezier(.3,1.6,.5,1),filter .2s!important}
        [data-leafy=main]:active,[data-leafy=tone]:active{border-radius:12px!important;filter:brightness(1.12)}
        [data-leafy=main] :is(span,div,b,p,strong){color:inherit!important;background:transparent!important}
        [data-leafy=tone] :is(span,div,b,p,strong){color:inherit!important;background:transparent!important}
        [data-leafy=main] svg:not([fill=none]),[data-leafy=tone] svg:not([fill=none]){fill:currentColor}
        [data-leafy=field]{color-scheme:MODE!important;background-color:FIELD!important;color:INK!important;border:1.5px solid transparent!important;border-radius:16px!important;box-shadow:none!important;caret-color:MAIN}
        [data-leafy=field][type=search],[data-leafy=field][role=combobox],[data-leafy=field][role=searchbox]{border-radius:999px!important}
        [data-leafy=field]:focus{border-color:MAIN!important;outline:none!important}
        [data-leafy=field]::placeholder{color:INK!important;opacity:.6}
        [data-leafy=box]{border-radius:20px!important}
        [data-leafy=link]{color-scheme:MODE!important;color:MAIN!important}
        dialog,[role=dialog]>div:only-child{border-radius:28px!important}
        """.replace("\n", " ");

    /** A constructed sheet, since many sites forbid added style elements; also into open shadow roots. */
    private static final String SCRIPT = """
        (() => {
          if (window.__leafy || !document.documentElement) return; window.__leafy = 1;
          const THIN = {THIN}, STYLED = {STYLED}, NIGHT = {NIGHT}, DARKENED = {DARKENED};
          const sheet = new CSSStyleSheet();
          sheet.replaceSync('{SHEET}');
          const dress = r => { if (STYLED && !r.adoptedStyleSheets.includes(sheet)) r.adoptedStyleSheets = [...r.adoptedStyleSheets, sheet]; };
          const rgb = s => { const m = (s || '').match(/[\\d.]+/g); return m && m.length > 2 ? [+m[0], +m[1], +m[2], m.length > 3 ? +m[3] : 1] : null; };
          const light = c => (c[0] * .3 + c[1] * .59 + c[2] * .11) / 255;
          const strong = c => { const a = Math.max(c[0], c[1], c[2]), b = Math.min(c[0], c[1], c[2]); return a - b > 40 && (a - b) / a > .3; };
          // The ground goes away where what is written on it stays readable on the glass.
          const ground = (e, c) => {
            const own = DARKENED || (light(c) < .5) === NIGHT;
            e.style.setProperty('background-color', own ? 'transparent' : `rgba(${c[0]},${c[1]},${c[2]},.82)`, 'important');
          };
          const over = e => {
            for (let p = e; p && p !== document.body; p = p.assignedSlot || p.parentElement || p.getRootNode().host) {
              const t = getComputedStyle(p);
              if (p.tagName === 'DIALOG' || /dialog|menu|listbox/.test(p.getAttribute('role') || '') || p.hasAttribute('aria-modal') || (t.position === 'fixed' && +t.zIndex > 10)) return true;
            }
            return false;
          };
          const floats = e => {
            for (let p = e; p && p !== document.body; p = p.assignedSlot || p.parentElement || p.getRootNode().host) if (/sticky|fixed/.test(getComputedStyle(p).position)) return true;
            return false;
          };
          const page = () => {
            for (const e of [document.documentElement, document.body]) {
              if (!e || e.__thin) continue;
              const c = rgb(getComputedStyle(e).backgroundColor);
              if (c && c[3] > .5) { e.__thin = 1; ground(e, c); }
            }
          };
          const thin = (e, b, t) => {
            if (/^(IMG|VIDEO|CANVAS|IFRAME|BUTTON|INPUT)$/.test(e.tagName)) return;
            const c = rgb(t.backgroundColor), wide = b.width > innerWidth * .9;
            if (!c || c[3] < .9 || !(b.width > innerWidth * .6 && b.height > innerHeight * .5 || wide && !strong(c))) return;
            // What the page scrolls under is glass of its own.
            if (wide && b.height < innerHeight * .5 && !strong(c) && floats(e)) {
              e.style.setProperty('background-color', `rgba(${c[0]},${c[1]},${c[2]},.55)`, 'important');
              e.style.setProperty('backdrop-filter', 'blur(20px) saturate(1.3)', 'important');
            } else if (!over(e)) ground(e, c);
          };
          const FIELD = 'input:not([type]),input[type=text],input[type=search],input[type=email],input[type=password],input[type=tel],input[type=url],input[type=number],textarea,select';
          const BUTTON = 'button,[role=button],input[type=submit],input[type=button],input[type=reset],a[class*=btn i],a[class*=button i]';
          const style = (e, b, t) => {
            if (e.dataset.leafy || b.width < 1) return;
            const c = rgb(t.backgroundColor), seen = c && c[3] > .15, edge = parseFloat(t.borderTopWidth) > 0 && t.borderTopStyle !== 'none' && (rgb(t.borderTopColor) || [0, 0, 0, 0])[3] > .1;
            if (e.matches(FIELD)) {
              // One inside a painted frame of its own stays a part of that frame.
              if ((seen || edge) && b.height >= 24) e.dataset.leafy = 'field';
            } else if (e.matches(BUTTON)) {
              if (b.height > 72 || b.height < 20 || b.width > innerWidth || e.querySelector('img,video') || t.backgroundImage.includes('url')) return;
              if (seen || t.backgroundImage.includes('gradient')) e.dataset.leafy = c && c[3] > .5 && !strong(c) || seen && c[3] <= .5 ? 'tone' : 'main';
              else if (edge) e.dataset.leafy = 'line';
            } else if (e.tagName === 'A') {
              if (e.closest('p,dd,blockquote,article li,main li,td') && !e.closest('nav,header,footer,[role=navigation]') && !e.querySelector('img,div') && !seen) e.dataset.leafy = 'link';
            } else {
              const r = parseFloat(t.borderTopLeftRadius);
              if (r > 2 && r < 20 && b.width > 90 && b.height > 60 && b.width < innerWidth && t.borderTopLeftRadius === t.borderBottomRightRadius) e.dataset.leafy = 'box';
            }
          };
          let due = 0, done = new WeakSet();
          const walk = root => {
            dress(root);
            let i = 0;
            for (const e of root.querySelectorAll('*')) {
              if (++i > 8000) break;
              if (e.shadowRoot) walk(e.shadowRoot);
              if (done.has(e) || /^(SCRIPT|STYLE|HEAD|META|LINK|PATH|G|BR|OPTION)$/i.test(e.tagName)) continue;
              const b = e.getBoundingClientRect();
              if (!b.width) continue;
              done.add(e);
              const t = getComputedStyle(e);
              if (THIN && e.childElementCount && e !== document.body) thin(e, b, t);
              if (STYLED) style(e, b, t);
            }
          };
          const all = () => { due = 0; if (THIN) page(); walk(document); };
          const soon = () => { if (!due) due = setTimeout(all, 200); };
          new MutationObserver(soon).observe(document.documentElement, {childList: true, subtree: true});
          all();
          // Styles that came later than what they paint.
          addEventListener('load', () => { done = new WeakSet(); soon(); setTimeout(() => { done = new WeakSet(); soon(); }, 1500); });
        })()""";
}
