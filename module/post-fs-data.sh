#!/system/bin/sh
# Early in the start; whatever is here holds Android up, so there is little.
umask 077
MODDIR=${0%/*}
cd "$MODDIR" || exit 1
HOME=/data/adb/leafy
mkdir -p "$HOME"

# Three starts in a row that never got to the end: first without the changes to
# Android itself, which are what can break it. The apps stay, or Android would
# throw their data away. Three more, and the whole module steps aside.
n=$(cat "$HOME/starts" 2>/dev/null)
n=$((${n:-0} + 1))
echo $n >"$HOME/starts"
if [ $n -gt 3 ] && [ ! -e "$HOME/calm" ]; then
  touch "$HOME/calm"
  echo 1 >"$HOME/starts"
  log -t leafyaosp "Android did not start 3 times: this time without hooks"
elif [ $n -gt 3 ]; then
  touch "$MODDIR/disable"
  [ -d ../zygisk_vector ] && touch ../zygisk_vector/disable
  log -t leafyaosp "Android did not start $((n - 1)) times: LeafyAOSP is switched off"
  rm -f "$HOME/starts"
  exit 0
fi
"$MODDIR/bin/leafyd" early
# There is a second space nobody should hear of.
[ -s /data/system/leafy-other ] && resetprop -n fw.show_multiuserui 0

# Is a module there and on?
on() { [ -d "../$1" ] && [ ! -e "../$1/disable" ] && [ ! -e "../$1/remove" ]; }

# Vector's way into apps, unless it is switched off or a module of its own.
if [ -e "$HOME/calm" ] || [ -e "$HOME/no-xposed" ] || on zygisk_vector || on zygisk_lsposed; then
  [ -d zygisk ] && rm -rf zygisk.off && mv zygisk zygisk.off
elif [ -d zygisk.off ]; then
  rm -rf zygisk
  mv zygisk.off zygisk
fi

# NeoZygisk. (Magisk may have its own switched on.)
[ "$ZYGISK_ENABLED" ] || [ -e "$HOME/calm" ] || [ -e "$HOME/no-zygisk" ] || on zygisksu || on rezygisk && exit 0
umask 022
T=/data/adb/neozygisk
rm -rf $T
mkdir -p $T/lib64
cp lib64/libzygisk.so $T/lib64/
chmod 555 $T $T/lib64
chcon -R u:object_r:system_file:s0 $T
./bin/zygisk-ptrace64 monitor &
