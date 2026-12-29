# Read by APatch and KernelSU when another module is installed.
# Everything stays under system/: Magic Mount-rs finds the partitions itself.
handle_partition() { :; }
mark_replace() {
  mkdir -p "$1"
  setfattr -n trusted.overlay.opaque -v y "$1"
}
install_module
