[CmdletBinding()]
param(
    [ValidateSet("release", "debug")]
    [string]$BuildProfile = "release",
    [switch]$SkipBindings,
    [switch]$SkipGradle,
    [switch]$SkipBudget,
    [switch]$Help,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$ExtraArgs
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if ($ExtraArgs) {
    foreach ($arg in $ExtraArgs) {
        switch ($arg) {
            "--release"       { $BuildProfile = "release" }
            "--debug"         { $BuildProfile = "debug" }
            "--skip-bindings" { $SkipBindings = $true }
            "--skip-gradle"   { $SkipGradle = $true }
            "--skip-budget"   { $SkipBudget = $true }
            "-h"              { $Help = $true }
            "--help"          { $Help = $true }
            default { throw "Неизвестный аргумент: $arg" }
        }
    }
}

if ($Help) {
    Write-Host "Использование: .\scripts\build-android.ps1 [--release|--debug] [--skip-bindings] [--skip-gradle] [--skip-budget]"
    exit 0
}

foreach ($cmd in @("cargo", "cargo-ndk")) {
    if (-not (Get-Command $cmd -ErrorAction SilentlyContinue)) {
        throw "Команда '$cmd' не найдена в PATH."
    }
}

if ([string]::IsNullOrWhiteSpace($env:ANDROID_NDK_HOME) -or -not (Test-Path $env:ANDROID_NDK_HOME -PathType Container)) {
    throw "ANDROID_NDK_HOME не задан или не существует."
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$ProjectRoot = (Resolve-Path (Join-Path $ScriptDir "..")).Path
$AndroidDir = Join-Path $ProjectRoot "android"
$JniLibsDir = Join-Path $AndroidDir "app\src\main\jniLibs"
$KotlinOutDir = Join-Path $AndroidDir "app\src\main\java"

Push-Location $ProjectRoot
try {
    Write-Host "==> [1/4] Сборка libttfast.so (arm64-v8a, armeabi-v7a)..." -ForegroundColor Cyan
    New-Item -ItemType Directory -Force -Path $JniLibsDir | Out-Null
    & cargo ndk -t arm64-v8a -t armeabi-v7a -o $JniLibsDir build --release -p tikfast-ffi
    if ($LASTEXITCODE -ne 0) { throw "cargo ndk failed ($LASTEXITCODE)" }

    if (-not $SkipBindings) {
        Write-Host "==> [2/4] Генерация UniFFI Kotlin-биндингов..." -ForegroundColor Cyan
        & cargo build --release -p tikfast-ffi
        if ($LASTEXITCODE -ne 0) { throw "cargo build host failed ($LASTEXITCODE)" }

        $HostLib = @(
            (Join-Path $ProjectRoot "target\release\ttfast.dll"),
            (Join-Path $ProjectRoot "target\release\libttfast.so")
        ) | Where-Object { Test-Path $_ } | Select-Object -First 1
        if (-not $HostLib) { throw "Host library ttfast.dll / libttfast.so not found." }

        New-Item -ItemType Directory -Force -Path $KotlinOutDir | Out-Null
        & cargo run --release -p tikfast-ffi --bin uniffi-bindgen -- generate --library $HostLib --config crates/ffi/uniffi.toml --language kotlin --out-dir $KotlinOutDir
        if ($LASTEXITCODE -ne 0) { throw "uniffi-bindgen failed ($LASTEXITCODE)" }
    }

    if ($SkipGradle) { exit 0 }

    Write-Host "==> [3/4] Сборка Android APK ($BuildProfile)..." -ForegroundColor Cyan
    $Task = if ($BuildProfile -eq "release") { "assembleRelease" } else { "assembleDebug" }
    $MaxMb = if ($BuildProfile -eq "release") { "20" } else { "60" }

    Push-Location $AndroidDir
    try {
        if (Test-Path ".\gradlew.bat") {
            & .\gradlew.bat $Task
        } else {
            & gradle $Task
        }
        if ($LASTEXITCODE -ne 0) { throw "Gradle $Task failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }

    $Candidates = if ($BuildProfile -eq "release") {
        @(
            (Join-Path $AndroidDir "app\build\outputs\apk\release\app-release.apk"),
            (Join-Path $AndroidDir "app\build\outputs\apk\release\app-release-unsigned.apk")
        )
    } else {
        @((Join-Path $AndroidDir "app\build\outputs\apk\debug\app-debug.apk"))
    }
    $ApkPath = $Candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $ApkPath) { throw "APK not found." }

    if (-not $SkipBudget) {
        Write-Host "==> [4/4] Проверка бюджета APK (<= $MaxMb МБ)..." -ForegroundColor Cyan
        & python (Join-Path $ScriptDir "check-apk-budget.py") $ApkPath --max-mb $MaxMb
        if ($LASTEXITCODE -ne 0) { throw "APK budget check failed." }
    }

    Write-Host "==> Готово: $ApkPath" -ForegroundColor Green
} finally {
    Pop-Location
}
