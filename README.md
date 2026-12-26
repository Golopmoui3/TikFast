# TikFast

Сверхбыстрый Android-клиент на **Rust** + тонком нативном UI (**Kotlin + Jetpack Compose + Media3 ExoPlayer**), визуально повторяющий TikTok, с холодным стартом ~0.5 с, потреблением ОЗУ <100 МБ и встроенными функциями мода без root.

## Архитектура

```text
+-------------------------------------------------------------------+
| Android UI (Kotlin + Jetpack Compose + Media3 ExoPlayer)          |
|  - VerticalPager (Подписки / Рекомендации) + PlayerPool (3x SV)   |
|  - CommentsBottomSheet, ProfileScreen, SearchScreen, ModSettings  |
|  - Видимый WebView-логин -> EncryptedSharedPreferences            |
|  - MediaStoreSaver -> Movies/TikFast & Music/TikFast              |
+---------------------------------+---------------------------------+
                                  | UniFFI 0.28 (libttfast.so)
+---------------------------------v---------------------------------+
| crates/ffi (TikFastEngine + единый Tokio runtime + logcat)        |
+-------+------------------+--------------------+-------------------+
        |                  |                    |
+-------v-------+ +--------v--------+ +---------v---------+
| crates/core   | | crates/provider | | crates/cache      |
| - models.rs   | | - FeedProvider  | | - DiskLruCache    |
| - FeedFilter  | | - MockProvider  | | - 127.0.0.1 HTTP  |
| - LocalStorage| | - WebApiProvider| |   Range proxy     |
|   (SQLite WAL)| |   (HTTP/2+SOCKS)| | - PrefetchManager |
+---------------+ +-----------------+ +---------+---------+
                                                |
                                      +---------v---------+
                                      | crates/downloader |
                                      | - Video / Carousel|
                                      |   / Audio + Retry |
                                      +-------------------+
```

Подробный контракт FFI и моделей зафиксирован в [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## Функции мода v1

| Возможность | Реализация |
|---|---|
| Вырезание рекламы, спонсоров, TikTok Shop, LIVE, стоп-слов | `crates/core/src/filter.rs` (`FeedFilter`) |
| Скачивание видео, фото-каруселей и аудио | `crates/downloader` + `MediaStoreSaver` (`Movies/TikFast`, `Music/TikFast`) |
| Плеер-твики | Автоскролл, полная перемотка `<10с`, скорость `0.5x–3x`, удержание правого края `2x`, «Чистый экран», зацикливание |
| Регион, язык, таймзона и SOCKS5/HTTP прокси | `RegionConfig` в `crates/provider` (`reqwest` + `rustls` + HTTP/2) |
| Опциональная авторизация | Видимый `WebViewLoginScreen` -> `EncryptedSharedPreferences` (без фоновых обходов капчи) |

**Осознанно не входит в v1:** камера с масками Effect House, монтаж дуэтов/сшивок, TikTok Shop, подарки/PK в стримах.

## Требования к сборке

- Rust stable + `rustup target add aarch64-linux-android armv7-linux-androideabi`
- `cargo install cargo-ndk`
- JDK 17 + Android SDK (`compileSdk 35`, `build-tools;35.0.0`) + Android NDK (`27.2.12479018`)
- Python 3.10+ (для `scripts/check-apk-budget.py`)

## Локальная сборка

### Linux / macOS

```bash
# Проверка Rust-ядра и тестов
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Сборка libttfast.so + UniFFI Kotlin bindings + Release APK + проверка бюджета <20 МБ
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
./scripts/build-android.sh --release
```

### Windows (PowerShell)

```powershell
cargo test --workspace
$env:ANDROID_NDK_HOME = "$env:ANDROID_HOME\ndk\27.2.12479018"
.\scripts\build-android.ps1 --release
```

## Контроль производительности и бюджета APK

### Чек-лист бюджета APK (<20 МБ)
- [x] `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true` в `Cargo.toml`
- [x] `isMinifyEnabled = true`, `isShrinkResources = true`, `android.enableR8.fullMode=true`
- [x] Отсутствие тяжёлых SDK (Firebase, аналитика, рекламные модули)
- [x] `jniLibs.useLegacyPackaging = false` + `zipalign -c -P 16` (Android 15 16 KB page alignment)
- [x] Автоматическая проверка `python3 scripts/check-apk-budget.py <apk> --max-mb 20`

### Замер холодного старта и ОЗУ на устройстве

```bash
# Холодный старт (цель: TotalTime ~500 ms)
adb shell am force-stop com.tikfast
adb shell am start -W -S com.tikfast/.MainActivity

# Потребление ОЗУ (цель: TOTAL PSS < 100 MB)
adb shell dumpsys meminfo com.tikfast
```

## CI/CD

- **`.github/workflows/ci.yml`**: `cargo fmt`, `cargo clippy -D warnings`, `cargo test`, сборка `libttfast.so` (`arm64-v8a` + `armeabi-v7a`), генерация UniFFI-биндингов, Debug APK и проверка структуры APK.
- **`.github/workflows/release.yml`**: Release APK, выравнивание `zipalign -p -P 16`, подпись через GitHub Secrets (`ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEYSTORE_ALIAS`), проверка бюджета `<20 МБ`, `SHASUMS256.txt` и публикация GitHub Release.
