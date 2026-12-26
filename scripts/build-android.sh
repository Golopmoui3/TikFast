#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
ANDROID_DIR="${PROJECT_ROOT}/android"
JNILIBS_DIR="${ANDROID_DIR}/app/src/main/jniLibs"
KOTLIN_OUT_DIR="${ANDROID_DIR}/app/src/main/java"

BUILD_PROFILE="release"
SKIP_BINDINGS=0
SKIP_GRADLE=0
SKIP_BUDGET=0

usage() {
  cat <<'EOF'
Использование: ./scripts/build-android.sh [опции]

Опции:
  --release         Собрать Release APK (по умолчанию, бюджет <= 20 МБ)
  --debug           Собрать Debug APK (бюджет <= 60 МБ)
  --skip-bindings   Не перегенерировать Kotlin-биндинги UniFFI
  --skip-gradle     Остановиться после сборки нативных .so и биндингов
  --skip-budget     Пропустить проверку scripts/check-apk-budget.py
  -h, --help        Показать справку
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --release) BUILD_PROFILE="release"; shift ;;
    --debug) BUILD_PROFILE="debug"; shift ;;
    --skip-bindings) SKIP_BINDINGS=1; shift ;;
    --skip-gradle) SKIP_GRADLE=1; shift ;;
    --skip-budget) SKIP_BUDGET=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Неизвестный аргумент: $1" >&2; usage >&2; exit 1 ;;
  esac
done

for cmd in cargo cargo-ndk; do
  command -v "$cmd" >/dev/null 2>&1 || { echo "Ошибка: '$cmd' не найден в PATH" >&2; exit 1; }
done

if [[ -z "${ANDROID_NDK_HOME:-}" || ! -d "${ANDROID_NDK_HOME}" ]]; then
  echo "Ошибка: ANDROID_NDK_HOME не задан или не существует." >&2
  exit 1
fi

cd "${PROJECT_ROOT}"

echo "==> [1/4] Сборка libttfast.so (arm64-v8a, armeabi-v7a)..."
mkdir -p "${JNILIBS_DIR}"
cargo ndk -t arm64-v8a -t armeabi-v7a -o "${JNILIBS_DIR}" build --release -p tikfast-ffi

if [[ "${SKIP_BINDINGS}" -eq 0 ]]; then
  echo "==> [2/4] Генерация UniFFI Kotlin-биндингов..."
  cargo build --release -p tikfast-ffi
  HOST_LIB="${PROJECT_ROOT}/target/release/libttfast.so"
  [[ -f "${HOST_LIB}" ]] || HOST_LIB="${PROJECT_ROOT}/target/release/libttfast.dylib"
  mkdir -p "${KOTLIN_OUT_DIR}"
  cargo run --release -p tikfast-ffi --bin uniffi-bindgen -- generate \
    --library "${HOST_LIB}" \
    --config crates/ffi/uniffi.toml \
    --language kotlin \
    --out-dir "${KOTLIN_OUT_DIR}"
fi

if [[ "${SKIP_GRADLE}" -eq 1 ]]; then
  echo "==> Готово (без Gradle)."
  exit 0
fi

echo "==> [3/4] Сборка Android APK (${BUILD_PROFILE})..."
if [[ "${BUILD_PROFILE}" == "release" ]]; then
  TASK="assembleRelease"
  MAX_MB="20"
  CANDIDATES=(
    "${ANDROID_DIR}/app/build/outputs/apk/release/app-release.apk"
    "${ANDROID_DIR}/app/build/outputs/apk/release/app-release-unsigned.apk"
  )
else
  TASK="assembleDebug"
  MAX_MB="60"
  CANDIDATES=("${ANDROID_DIR}/app/build/outputs/apk/debug/app-debug.apk")
fi

(cd "${ANDROID_DIR}" && if [[ -x ./gradlew ]]; then ./gradlew "${TASK}"; else gradle "${TASK}"; fi)

APK_PATH=""
for c in "${CANDIDATES[@]}"; do
  if [[ -f "$c" ]]; then APK_PATH="$c"; break; fi
done
[[ -n "${APK_PATH}" ]] || { echo "Ошибка: APK не найден." >&2; exit 1; }

if [[ "${SKIP_BUDGET}" -eq 0 ]]; then
  echo "==> [4/4] Проверка бюджета APK (<= ${MAX_MB} МБ)..."
  python3 "${SCRIPT_DIR}/check-apk-budget.py" "${APK_PATH}" --max-mb "${MAX_MB}"
fi

echo "==> Готово: ${APK_PATH}"
