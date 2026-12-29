#!/system/bin/sh
# LeafyAOSP is the metamodule: the files of all modules go over the system's
# here, with Magic Mount-rs. Only where the phone has no other one.
MODDIR=${0%/*}
KEEP=/data/adb/magic_mount
# Starts that never got to the end, not even without hooks: nothing at all, then.
[ -e "$MODDIR/disable" ] && exit 0
[ -e /data/adb/leafy/calm ] && [ "$(cat /data/adb/leafy/starts 2>/dev/null || echo 0)" -ge 3 ] && exit 0
mkdir -p "$KEEP"
[ -f "$KEEP/config.toml" ] || echo "mountsource = \"$([ "$APATCH" ] && echo APatch || echo KSU)\"" >"$KEEP/config.toml"
PATH="$MODDIR/quiet:$PATH" "$MODDIR/bin/mount-rs"
n=$?
[ $n = 0 ] && [ -x /data/adb/ksud ] && [ -z "$APATCH" ] && /data/adb/ksud kernel notify-module-mounted
exit $n
