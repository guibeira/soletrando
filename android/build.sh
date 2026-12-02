#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
sdk=
for candidate in "${ANDROID_HOME:-}" "${ANDROID_SDK_ROOT:-}" "$HOME/Android/Sdk" "$HOME/Library/Android/sdk"; do
    if [[ -n "$candidate" && -f "$candidate/platforms/android-36/android.jar" && -d "$candidate/build-tools/35.0.0" ]]; then
        sdk=$candidate
        break
    fi
done
if [[ -z "$sdk" ]]; then
    echo "Set ANDROID_HOME to an Android SDK with platform 36 and build tools 35.0.0." >&2
    exit 1
fi

mkdir -p "$root/target/android-gradle" "$root/target/android-home"
if [[ $# -eq 0 ]]; then
    set -- :app:lintDebug :app:assembleDebug
fi

docker run --rm --user "$(id -u):$(id -g)" \
    -e ANDROID_HOME=/sdk \
    -e ANDROID_USER_HOME=/work/target/android-home \
    -e GRADLE_USER_HOME=/work/target/android-gradle \
    -e JAVA_TOOL_OPTIONS=-Duser.home=/work/target/android-home \
    -v "$sdk:/sdk:ro" -v "$root:/work" -w /work/android \
    gradle:8.13-jdk17 gradle --no-daemon "$@"
