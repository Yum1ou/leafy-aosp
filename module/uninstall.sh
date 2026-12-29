#!/system/bin/sh
# Everything goes back to what it was before. What runs other
# modules goes with it: they need another metamodule, Zygisk and Vector then.
MODDIR=${0%/*}
until [ "$(getprop sys.boot_completed)" = 1 ]; do sleep 2; done
pkill leafyd
ime reset >/dev/null 2>&1
"$MODDIR/bin/leafyd" undo
umount /system/etc/hosts 2>/dev/null
# The copies of what was made in the apps: locked now, so found by number.
N=$(cat /data/adb/leafy/keep-number 2>/dev/null)
[ "$N" ] && find /data/misc_ce/0 -mindepth 1 -maxdepth 1 -inum "$N" -exec rm -rf {} +
rm -rf /data/adb/leafy /data/system/leafy-held
rm -rf /data/adb/magic_mount
[ -d /data/adb/modules/zygisksu ] || rm -rf /data/adb/neozygisk
[ -d /data/adb/modules/zygisk_vector ] || rm -rf /data/adb/lspd
