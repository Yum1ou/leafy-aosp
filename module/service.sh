#!/system/bin/sh
umask 077
MODDIR=${0%/*}
HOME=/data/adb/leafy
# A module that mounts the others is called twice.
mkdir /dev/.leafy-up 2>/dev/null || exit 0
# Vector's service; `zygisk` is put aside when it is not ours to run.
# It restarts Android when it did not get in: once, or the fuse below would take
# that for a fall and switch all of Leafy off.
[ -d "$MODDIR/zygisk" ] && (cd "$MODDIR/xps" && exec unshare --propagation slave -m "$MODDIR/xps/daemon" --system-server-max-retry=1) &
# It would tell at every start that it is there. Told once not to, before
# Android is up; no notification of its is ever seen.
[ -d "$MODDIR/zygisk" ] && [ ! -f "$HOME/vector-quiet" ] && (
  for _ in $(seq 60); do
    "$MODDIR/xps/cli" config set status-notification false 2>/dev/null | grep -q Success && touch "$HOME/vector-quiet" && break
    sleep 1
  done
) &
# Android that falls again and again before it is up: without the module, then.
last= falls=0
until [ "$(getprop sys.boot_completed)" = 1 ]; do
  now=$(pidof system_server)
  if [ "$now" ] && [ "$now" != "$last" ]; then
    [ "$last" ] && falls=$((falls + 1))
    last=$now
  fi
  if [ $falls -ge 3 ]; then
    # First without the hooks only, so that the apps and their data stay.
    if [ -e "$HOME/calm" ]; then touch "$MODDIR/disable"; else touch "$HOME/calm"; fi
    rm -f "$HOME/starts"
    logcat -d -b crash >"$HOME/crash" 2>/dev/null
    sync
    reboot
    exit
  fi
  sleep 1
done
# It lives: a crash of the interface comes in the first moments.
(sleep 30 && [ "$(pidof com.android.systemui)" ] && rm -f "$HOME/starts") &

# The hooks are switched on in Vector once; later it is the user's choice.
CLI=/data/adb/lspd/cli
# A start on which our app was missing made Vector forget it. (One switched off by
# the user keeps the list of apps it is for.)
[ -f "$HOME/vector-on" ] && [ -x $CLI ] && $CLI scope ls org.leafy.settings 2>/dev/null | grep -q "No records" && rm -f "$HOME/vector-on"
if [ ! -f "$HOME/vector-on" ]; then
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    if [ -x $CLI ] && $CLI modules enable org.leafy.settings | grep -q "Enabled: \[org" &&
      $CLI scope set org.leafy.settings system/0 com.android.systemui/0 com.android.launcher3/0 com.android.settings/0 com.android.permissioncontroller/0 com.android.packageinstaller/0 com.android.intentresolver/0 com.android.providers.contacts/0 com.android.providers.media.module/0 com.google.android.providers.media.module/0; then
      touch "$HOME/vector-on"
      "$MODDIR/bin/leafyd" say "$(case "$(getprop persist.sys.locale)" in pl*) echo "Uruchom telefon jeszcze raz, żeby wszystkie ustawienia zadziałały." ;; *) echo "Restart the phone once more: then every setting works." ;; esac)" >/dev/null 2>&1
      break
    fi
    sleep 6
  done
fi

# Our keyboard and home screen, once; later they are the user's choice. A start
# without the module takes the apps away, and Android forgets the choice: an app
# that came back is installed anew, and gets its place again.
born() { dumpsys package org.leafy.$1 | grep -m 1 firstInstallTime; }
fresh() { [ "$(cat "$HOME/$1" 2>/dev/null)" != "$(born $1)" ]; }
settle() { born $1 >"$HOME/$1"; }
# Android throws the data of such an app away as well: what was chosen in Leafy comes back.
back() { # from, the folder Android made for the app, a folder in it
  [ -d "$1" ] && [ -d "$2" ] || return
  mkdir -p "$2/$3" && cp -r "$1/." "$2/$3/"
  # Whose it is and its label, both as the app itself would have made them.
  chown -R "$(stat -c %u:%g "$2")" "$2/${3%%/*}"
  label "$2" "${3%%/*}"
}
# (Early in the start the folder may not have its categories yet.)
# Root managers run this with a busybox, whose chcon and stat know less.
label() { /system/bin/chcon -R "$(/system/bin/stat -c %C "$1" | sed "s/:s0$/:s0:c512,c768/")" "$1/$2"; }
SETTINGS=/data/user_de/0/org.leafy.settings/files
if fresh settings; then
  if [ -s "$HOME/leafy.conf" ] && [ -d "$SETTINGS" ]; then
    mkdir -p "$HOME/keep/settings"
    cp "$HOME/leafy.conf" "$HOME/keep/settings/"
    back "$HOME/keep/settings" "${SETTINGS%/files}" files
    content call --uri content://org.leafy.settings --method changed >/dev/null 2>&1
  fi
  settle settings
fi
# (The other apps' things: leafyd, keep.rs.)
if [ -e "$HOME/calm" ] && [ ! -e "$HOME/calm-told" ]; then
  touch "$HOME/calm-told"
  "$MODDIR/bin/leafyd" say "$(case "$(getprop persist.sys.locale)" in pl*) echo "Android kilka razy nie wstał, więc Leafy działa bez zmian w systemie. Włączysz je z powrotem w Jądro i root: wyłącz i włącz Xposed." ;; *) echo "Android failed to start a few times, so Leafy runs without its changes to the system. Kernel and root: turn Xposed off and on to have them back." ;; esac)" >/dev/null 2>&1
fi
{
  if fresh keyboard; then
    K=org.leafy.keyboard/org.leafy.app.Keyboard
    ime enable $K && ime set $K && settle keyboard
    # Files and photos of their own are what these two are for.
    for a in files gallery; do appops set org.leafy.$a MANAGE_EXTERNAL_STORAGE allow; done
  fi
  if fresh home; then
    cmd role add-role-holder android.app.role.HOME org.leafy.home && settle home && am start -a android.intent.action.MAIN -c android.intent.category.HOME
  fi
  # An alarm nobody hears is none.
  if fresh clock; then
    pm grant org.leafy.clock android.permission.POST_NOTIFICATIONS && appops set org.leafy.clock USE_FULL_SCREEN_INTENT allow && settle clock
  fi
  # For wallpapers that move to the music: Android counts the phone's own sound as recording.
  pm grant org.leafy.settings android.permission.RECORD_AUDIO
  # Calls, messages and pages: with the role come the permissions it needs.
  for a in phone:DIALER messages:SMS browser:BROWSER; do
    n=${a%:*}
    fresh $n && cmd role add-role-holder android.app.role.${a#*:} org.leafy.$n && settle $n
  done
  # It is the installer here, so it is trusted to install.
  fresh store && appops set org.leafy.store REQUEST_INSTALL_PACKAGES allow && settle store
} >/dev/null 2>&1

# Should it ever fall, it gets up again, but not in a hurry.
while [ ! -f "$MODDIR/disable" ] && [ ! -f "$MODDIR/remove" ]; do
  "$MODDIR/bin/leafyd" >"$HOME/log" 2>&1
  sleep 20
done
