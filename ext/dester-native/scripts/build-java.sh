#!/bin/sh
set -eu

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"

SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
AAR="$ROOT/vendor/android/libvlc-all-3.7.8.aar"

[ -f "$AAR" ] || {
    echo "LibVLC AAR not found: $AAR" >&2
    exit 1
}

cd "$SCRIPT_DIR"

echo "Using VLC: $AAR"

rm -rf build
mkdir -p build/classes android

unzip -o -q "$AAR" classes.jar -d build

javac --release 11 \
    -classpath "$SDK/platforms/android-35/android.jar:build/classes.jar" \
    -d build/classes \
    ../java/com/dester/player/VlcPlayer.java

jar cf android/vlc-player.jar -C build/classes .

echo "Built android/vlc-player.jar"
