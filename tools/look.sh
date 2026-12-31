#!/usr/bin/env bash
# Builds the app the quick way (the look profile) and takes a screenshot of each view asked for, side by side in
# time, under a virtual screen. For the cloud, where there is no display or GPU.
#
#   tools/look.sh "--demo Pool" "--demo Momentum 40" "--scene Silo"
#
# Each argument is what one run of the app is given. Pictures go to target/look-shots/, named after it.
# WAIT: seconds before the picture (default 4). SIZE: of the screen (default 1280x800).
set -euo pipefail
cd "$(dirname "$0")/.."
[ $# -gt 0 ] || { sed -n '2,9s/^# \{0,1\}//p' "$0"; exit 2; }

if ! command -v import >/dev/null || ! command -v Xvfb >/dev/null || [ ! -e /usr/share/vulkan/icd.d/lvp_icd.json ]; then
  echo "missing packages: apt-get install -y mesa-vulkan-drivers xvfb imagemagick libxkbcommon-x11-0" >&2
  exit 2
fi

cargo build --profile look -p sand
out=target/look-shots
mkdir -p "$out"

shot() { # display number, the app's arguments
  local name display=":$1" screen app status=0
  name=$(tr -cs 'A-Za-z0-9' '-' <<<"$2" | sed 's/^-*//; s/-*$//')
  rm -f "$out/$name.png"
  Xvfb "$display" -screen 0 "${SIZE:-1280x800}x24" >/dev/null 2>&1 &
  screen=$!
  sleep 0.5
  local args
  read -ra args <<<"$2"
  DISPLAY=$display WAYLAND_DISPLAY='' VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
    target/look/sand "${args[@]}" >"$out/$name.log" 2>&1 &
  app=$!
  sleep "${WAIT:-4}"
  if kill -0 "$app" 2>/dev/null && import -display "$display" -window root "$out/$name.png"; then
    echo "$out/$name.png"
  else
    echo "no picture of '$2', see $out/$name.log" >&2
    status=1
  fi
  kill "$app" "$screen" 2>/dev/null || true
  wait "$app" "$screen" 2>/dev/null || true
  return $status
}

# A few at a time: each draws on the CPU.
failed=0 n=89
while [ $# -gt 0 ]; do
  jobs=()
  for view in "${@:1:3}"; do
    n=$((n + 1))
    shot $n "$view" &
    jobs+=($!)
  done
  for job in "${jobs[@]}"; do wait "$job" || failed=1; done
  shift $(($# < 3 ? $# : 3))
done
exit $failed
