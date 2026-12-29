# Runs while the module is being installed (APatch, KernelSU, Magisk).
SKIPUNZIP=0

say() {
  if [ "$PL" ]; then ui_print "- $2"; else ui_print "- $1"; fi
}
case "$(settings get system system_locales 2>/dev/null)$(getprop persist.sys.locale)" in *pl*) PL=1 ;; *) PL= ;; esac

[ "$API" -ge 36 ] || abort "! Android 16+ (API $API)"
[ "$API" = 37 ] || say "Made for Android 17. Here some settings may do nothing." "Zrobione dla Androida 17. Tutaj część ustawień może nic nie robić."
case "$ARCH" in
  arm64) A=arm64 ;;
  x64) A=x86_64 ;;
  *) abort "! arm64 / x86_64: $ARCH" ;;
esac
[ -d "$MODPATH/abi/$A" ] || abort "! $A"
cp -af "$MODPATH/abi/$A/." "$MODPATH/"
rm -rf "$MODPATH/abi"
set_perm_recursive "$MODPATH" 0 0 0755 0644
set_perm_recursive "$MODPATH/bin" 0 0 0755 0755
set_perm_recursive "$MODPATH/quiet" 0 0 0755 0755
set_perm_recursive "$MODPATH/lib64" 0 0 0755 0644 u:object_r:system_lib_file:s0
# Vector: runs the hooks, Leafy's and those of other Xposed modules.
set_perm_recursive "$MODPATH/xps/bin" 0 2000 0755 0755 u:object_r:xposed_file:s0
set_perm "$MODPATH/xps/daemon" 0 0 0744
set_perm "$MODPATH/xps/cli" 0 0 0744
# A name of its own on every phone, so that no app can look for it.
name=$(tr -dc 'a-z0-9' </dev/urandom | head -c 32)
sed -i "s/5291374ceda0aef7c5d86cd2a4f6a3ac/$name/g" "$MODPATH/xps/daemon.apk" "$MODPATH"/xps/bin/dex2oat*

# Leafy's sound effects, for the audio service: the phone's own list of effects
# with one more in it. Phones with the newest kind of service have no such list
# and use Android's effects instead.
effects() { # folder of libraries, which build
  [ -d "/vendor/$1/soundfx" ] && [ -f "$MODPATH/fx/$2/libleafyfx.so" ] || return
  mkdir -p "$MODPATH/system/vendor/$1/soundfx"
  cp "$MODPATH/fx/$2/libleafyfx.so" "$MODPATH/system/vendor/$1/soundfx/"
  set_perm "$MODPATH/system/vendor/$1/soundfx/libleafyfx.so" 0 0 0644 u:object_r:vendor_file:s0
  FX=1
}
case "$ARCH" in arm64) effects lib64 arm64; effects lib arm ;; x64) effects lib64 x86_64 ;; esac
if [ "$FX" ]; then
  find /vendor/etc /odm/etc -name 'audio_effects*.xml' ! -name '*config*' 2>/dev/null | while read -r f; do
    case "$f" in /vendor/*) to="$MODPATH/system$f" ;; *) to="$MODPATH/system$f" ;; esac
    mkdir -p "${to%/*}"
    # (An update sees the list it made itself.)
    grep -v leafyfx "$f" | sed -e 's|^\([[:space:]]*\)<libraries>.*|&\n\1    <library name="leafyfx" path="libleafyfx.so"/>|' \
      -e 's|^\([[:space:]]*\)<effects>.*|&\n\1    <effect name="leafyfx" library="leafyfx" uuid="1eaf0001-5f58-4c45-8146-59414f535001"/>|' >"$to"
    set_perm "$to" 0 0 0644 u:object_r:vendor_configs_file:s0
  done
fi
rm -rf "$MODPATH/fx"

# Mounting, Zygisk and Xposed are inside. One of them that the phone has
# already goes first, and ours rests.
M=/data/adb/modules
other=
for d in "$M"/* /data/adb/modules_update/*; do
  case "$d" in */leafyaosp) continue ;; esac
  grep -qE '^metamodule=(1|true)' "$d/module.prop" 2>/dev/null && [ ! -e "$d/remove" ] && other=${d##*/}
done
if [ "$other" ]; then
  say "Modules are mounted by $other, as before" "Moduły montuje $other, jak dotąd"
else
  echo metamodule=1 >>"$MODPATH/module.prop"
  # The installer would move partitions out of system/, where ours looks for them.
  handle_partition() { :; }
fi


# Magisk leaves out every module with a part for Zygisk while its own is off.
if [ ! -x /data/adb/apd ] && [ ! -x /data/adb/ksud ] && [ ! -d "$M/zygisksu" ]; then
  magisk --sqlite "REPLACE INTO settings (key,value) VALUES('zygisk',1)" >/dev/null 2>&1
fi

mkdir -p /data/adb/leafy
chmod 700 /data/adb/leafy
"$MODPATH/bin/leafyd" fonts
rm -f /data/adb/leafy/calm /data/adb/leafy/calm-told /data/adb/leafy/starts /data/adb/leafy/vector-on /data/adb/leafy/vector-quiet
say "After the restart look into Settings: Display, Security, Battery…" "Po restarcie zajrzyj do Ustawień: Wyświetlacz, Bezpieczeństwo, Bateria…"
