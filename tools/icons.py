#!/usr/bin/env python3
"""Icons LeafyUI's own set has not: a small font cut from Material Symbols
Rounded (Apache-2.0) and their names for Rust.   tools/icons.py FONT.ttf
Needs fontTools."""
import sys
from pathlib import Path
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ROOT = Path(__file__).resolve().parent.parent
NAMES = """call call_end call_made call_received call_missed dialpad voicemail contacts person person_add star chat send mic mic_off
volume_up bluetooth pause add swap_calls merge videocam photo_camera backspace search more_vert delete block edit share attach_file image
sms event calendar_month today my_location notifications sunny partly_cloudy_day cloud rainy thunderstorm weather_snowy foggy
partly_cloudy_night water_drop air humidity_percentage wb_twilight thermostat visibility compress play_arrow skip_next skip_previous shuffle
repeat repeat_one favorite queue_music lyrics album artist equalizer music_note library_music fiber_manual_record stop flash_on flash_off
flash_auto cameraswitch timer hdr_on grid_on settings close arrow_back arrow_forward refresh tab bookmark history home lock lock_open shield
download check warning info apps sports_esports work group public language qr_code_scanner translate map mail group_add link content_copy
open_in_new menu radar expand_more expand_less chevron_right movie navigation umbrella light_mode dark_mode bedtime android key fingerprint
cake phone_in_talk phone_paused forum schedule undo redo crop draw blur_on title fit_screen auto_awesome speed high_quality usb
headphones graphic_eq folder description tune science store palette bolt lan domino_mask desktop_windows cookie visibility_off verified package_2 update swap_vert volume_off play_circle
drafts inbox archive reply forward report password tag
rotate_right flip save contrast vignette brush style
rocket_launch pets savings school restaurant local_cafe fitness_center flight directions_car train shopping_cart account_balance credit_card
medication eco local_florist key_vertical diamond celebration redeem extension code terminal newspaper book menu_book piano casino toys_fan skull
bug_report handyman payments storefront local_fire_department ac_unit filter_vintage
alarm battery_full battery_charging_full smart_toy screenshot_region speaker neurology account_tree radio cloud_download mobile memory hard_drive wifi wifi_2_bar wifi_1_bar keyboard content_paste
assignment select_all content_cut first_page last_page keyboard_hide""".split()

font = TTFont(sys.argv[1])
cmap = {}
for code, glyph in font.getBestCmap().items():
    cmap.setdefault(glyph, code)
missing = [n for n in NAMES if n not in cmap]
if missing:
    sys.exit(f"not in the font: {missing}")
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable


def cut(name, fill):
    font = instantiateVariableFont(TTFont(sys.argv[1]), {"FILL": fill, "wght": 500, "opsz": 24, "GRAD": 0})
    opts = subset.Options(layout_features=[], glyph_names=False, hinting=False, notdef_outline=True, name_IDs=[1, 2, 13])
    s = subset.Subsetter(opts)
    s.populate(unicodes=[cmap[n] for n in NAMES])
    s.subset(font)
    # Private codepoints of our own: nothing else in the app uses them.
    own = {0xF0000 + i: font.getBestCmap()[cmap[n]] for i, n in enumerate(NAMES)}
    t = CmapSubtable.newSubtable(12)
    t.platformID, t.platEncID, t.language, t.cmap = 3, 10, 0, own
    font["cmap"].tables = [t]
    out = ROOT / "apps/host/fonts" / name
    font.save(out)
    return out


out = cut("More.ttf", 1)
cut("MoreLine.ttf", 0)
rows = "".join(f"pub const {n.upper()}: char = '\\u{{{0xF0000 + i:x}}}';\n" for i, n in enumerate(NAMES))
# Good as an app's sign: no arrows and the like.
PLAIN = """call_end call_made call_received call_missed mic_off add swap_calls merge backspace more_vert attach_file skip_next skip_previous repeat_one
flash_off arrow_back arrow_forward close expand_more expand_less chevron_right open_in_new menu undo redo volume_off visibility_off update swap_vert
fit_screen phone_paused phone_in_talk rotate_right compress content_copy select_all content_cut fiber_manual_record stop pause check""".split()
signs = "\n#[allow(dead_code)]\npub const ALL: &[char] = &[" + ", ".join(n.upper() for n in NAMES if n not in PLAIN) + "];\n"
(ROOT / "apps/host/src/g.rs").write_text("//! Written by tools/icons.py: the icons of fonts/More.ttf.\n\n" + rows + signs)
print(out.stat().st_size, len(NAMES))
