<#
.SYNOPSIS
  Build, test and run the Android app on Windows. See docs/android-on-windows.md.

.EXAMPLE
  scripts\android.ps1 setup-env
  scripts\android.ps1 build [debug|release]
  scripts\android.ps1 test [rust]
  scripts\android.ps1 emulator [-Window] [-Stop]
  scripts\android.ps1 install
  scripts\android.ps1 shot [file.png]
#>
#Requires -Version 5.1
[CmdletBinding()]
param(
  [Parameter(Position = 0)]
  [ValidateSet('setup-env', 'build', 'test', 'emulator', 'install', 'shot')]
  [string]$Command = 'build',
  [Parameter(Position = 1)]
  [string]$Arg,
  [switch]$Window,
  [switch]$Stop
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Repo = Split-Path -Parent $PSScriptRoot
# Everything this script installs or caches lives under one folder.
$Tools = if ($env:MOUSSE_ANDROID_TOOLS) { $env:MOUSSE_ANDROID_TOOLS } else { 'J:\plusie' }
$Avd = if ($env:MOUSSE_AVD) { $env:MOUSSE_AVD } else { 'mousse_api36' }
$EmulatorPort = 5580
$AppId = 'work.mousse.mobile'
$SigningProperties = "$Tools\keys\mousse-mobile-upload.properties"

# Pinned versions come from the files CI and Gradle already use.
$Gradle = Get-Content "$Repo\android\app\build.gradle.kts" -Raw
$NdkVersion = [regex]::Match($Gradle, 'ndkVersion = "([^"]+)"').Groups[1].Value
$CompileSdk = [regex]::Match($Gradle, 'compileSdk = (\d+)').Groups[1].Value
$RustVersion = [regex]::Match((Get-Content "$Repo\.github\workflows\ci.yml" -Raw), 'RUST_VERSION: (\S+)').Groups[1].Value
$RustToolchain = "$RustVersion-x86_64-pc-windows-msvc"
$BuildTools = '35.0.0'
$SystemImages = @(
  "system-images;android-$CompileSdk;google_apis_playstore;x86_64",
  "system-images;android-$CompileSdk;google_apis;x86_64"
)

function Invoke-Checked {
  param([string]$Exe, [string[]]$Arguments)
  & $Exe @Arguments
  if ($LASTEXITCODE -ne 0) { throw "$Exe $($Arguments -join ' ') failed with exit code $LASTEXITCODE" }
}

function Get-JavaMajor([string]$JavaHome) {
  $release = Join-Path $JavaHome 'release'
  if (-not (Test-Path $release)) { return 0 }
  $m = Select-String -Path $release -Pattern 'JAVA_VERSION="(\d+)' | Select-Object -First 1
  if ($m) { [int]$m.Matches[0].Groups[1].Value } else { 0 }
}

function Find-AndroidSdk {
  $candidates = @($env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, "$Tools\android-sdk", "$env:LOCALAPPDATA\Android\Sdk") |
    Where-Object { $_ }
  foreach ($sdk in $candidates) { if (Test-Path "$sdk\ndk\$NdkVersion") { return $sdk } }
  foreach ($sdk in $candidates) { if (Test-Path "$sdk\cmdline-tools\latest\bin\sdkmanager.bat") { return $sdk } }
  throw "No Android SDK found. Install the Android command-line tools to $Tools\android-sdk\cmdline-tools\latest, then run setup-env."
}

function Find-Rustup {
  foreach ($r in @("$Tools\cargo\bin\rustup.exe", "$env:USERPROFILE\.cargo\bin\rustup.exe")) { if (Test-Path $r) { return $r } }
  $cmd = Get-Command rustup.exe -ErrorAction SilentlyContinue
  if ($cmd) { return $cmd.Source }
  return $null
}

function Find-GitBash {
  $git = Get-Command git.exe -ErrorAction SilentlyContinue
  if ($git) {
    $gitRoot = Split-Path -Parent (Split-Path -Parent $git.Source)
    if (Test-Path "$gitRoot\bin\bash.exe") { return "$gitRoot\bin\bash.exe" }
  }
  if (Test-Path "$env:ProgramFiles\Git\bin\bash.exe") { return "$env:ProgramFiles\Git\bin\bash.exe" }
  # C:\Windows\System32\bash.exe is WSL, which cannot run the Windows NDK.
  throw 'Git for Windows (Git Bash) is required.'
}

function Set-AndroidEnv {
  if (-not (Test-Path $Tools)) { New-Item -ItemType Directory -Force $Tools | Out-Null }
  $javaHomes = @($env:MOUSSE_JAVA_HOME, "$env:ProgramFiles\Android\Android Studio\jbr", $env:JAVA_HOME) | Where-Object { $_ }
  $env:JAVA_HOME = $javaHomes | Where-Object { (Get-JavaMajor $_) -ge 17 } | Select-Object -First 1
  if (-not $env:JAVA_HOME) { throw 'JDK 17 or newer is required (Android Studio ships one). Set MOUSSE_JAVA_HOME.' }

  $env:ANDROID_HOME = Find-AndroidSdk
  $env:ANDROID_SDK_ROOT = $env:ANDROID_HOME
  $env:ANDROID_NDK_HOME = "$env:ANDROID_HOME\ndk\$NdkVersion"
  $env:ANDROID_AVD_HOME = "$Tools\avd"
  $env:GRADLE_USER_HOME = "$Tools\gradle"
  $env:RUSTUP_HOME = "$Tools\rustup"
  $env:CARGO_HOME = "$Tools\cargo"
  $env:RUSTUP_TOOLCHAIN = $RustToolchain
  $env:npm_config_cache = "$Tools\npm-cache"
  $env:MOUSSE_RELEASE_DIR = "$Tools\release" -replace '\\', '/'
  # Gradle signs and drops x86_64 whenever this is set, so only release builds get it.
  if ($env:MOUSSE_ANDROID_SIGNING_PROPERTIES) { $script:SigningProperties = $env:MOUSSE_ANDROID_SIGNING_PROPERTIES }
  Remove-Item env:MOUSSE_ANDROID_SIGNING_PROPERTIES -ErrorAction SilentlyContinue

  $path = @("$env:JAVA_HOME\bin", "$env:ANDROID_HOME\platform-tools", "$env:ANDROID_HOME\emulator",
    "$env:ANDROID_HOME\cmdline-tools\latest\bin", "$Tools\cargo\bin", "$Tools\node")
  $rustup = Find-Rustup
  if ($rustup) { $path += Split-Path -Parent $rustup }
  $env:PATH = (($path | Where-Object { Test-Path $_ }) + $env:PATH) -join ';'
}

function Install-SdkPackages {
  $sdkmanager = "$env:ANDROID_HOME\cmdline-tools\latest\bin\sdkmanager.bat"
  $want = @("platforms;android-$CompileSdk", "build-tools;$BuildTools", "ndk;$NdkVersion", 'platform-tools', 'emulator')
  $missing = $want | Where-Object { -not (Test-Path ("$env:ANDROID_HOME\" + ($_ -replace ';', '\'))) }
  if (-not ($SystemImages | Where-Object { Test-Path ("$env:ANDROID_HOME\" + ($_ -replace ';', '\')) })) { $missing += $SystemImages[0] }
  if ($missing) {
    Write-Host "Installing Android packages: $($missing -join ', ')"
    Invoke-Checked $sdkmanager (@("--sdk_root=$env:ANDROID_HOME") + $missing)
  } else {
    Write-Host "Android SDK at $env:ANDROID_HOME has every pinned package."
  }
}

function Install-Rust {
  if (-not (Find-Rustup)) {
    $init = "$Tools\tmp\rustup-init.exe"
    New-Item -ItemType Directory -Force (Split-Path $init) | Out-Null
    Invoke-WebRequest https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe -OutFile $init
    Invoke-Checked $init @('-y', '--no-modify-path', '--default-toolchain', 'none')
    Set-AndroidEnv
  }
  # --no-self-update: a shared rustup lives outside CARGO_HOME and must not be touched.
  Invoke-Checked (Find-Rustup) @('toolchain', 'install', $RustToolchain, '--no-self-update', '--profile', 'minimal',
    '--component', 'rustfmt', '--component', 'clippy',
    '--target', 'aarch64-linux-android', '--target', 'x86_64-linux-android')
  $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
  $vc = if (Test-Path $vswhere) { & $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath }
  if (-not $vc) { Write-Warning 'MSVC C++ build tools are missing; the host Rust build needs them (admin install of VS Build Tools with "Desktop development with C++").' }
}

function Install-MobileMcp {
  $node = Get-Command node.exe -ErrorAction SilentlyContinue
  $npm = Get-Command npm.cmd -ErrorAction SilentlyContinue
  if (-not ($node -and $npm)) {
    $index = Invoke-RestMethod https://nodejs.org/dist/index.json
    $v = ($index | Where-Object { $_.lts -and $_.version -like 'v24.*' } | Select-Object -First 1).version
    $dl = "$Tools\tmp\node-$v"
    New-Item -ItemType Directory -Force $dl | Out-Null
    $zip = "$dl\node.zip"
    Invoke-WebRequest "https://nodejs.org/dist/$v/node-$v-win-x64.zip" -OutFile $zip
    $sums = (Invoke-WebRequest "https://nodejs.org/dist/$v/SHASUMS256.txt" -UseBasicParsing).Content -split "`n"
    $expected = (($sums | Select-String "node-$v-win-x64.zip").ToString() -split '\s+')[0]
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $expected) { throw 'Node download checksum mismatch.' }
    Expand-Archive $zip -DestinationPath $dl
    Move-Item "$dl\node-$v-win-x64" "$Tools\node"
    Remove-Item -Recurse -Force $dl
    Set-AndroidEnv
  }
  $mcp = "$Tools\mcp"
  New-Item -ItemType Directory -Force $mcp | Out-Null
  if (-not (Test-Path "$mcp\package.json")) { '{ "name": "local-mcp", "private": true }' | Set-Content "$mcp\package.json" }
  Push-Location $mcp
  try { Invoke-Checked npm.cmd @('install', '--no-fund', '--no-audit', '@mobilenext/mobile-mcp@latest') } finally { Pop-Location }
}

function New-Avd {
  if (Test-Path "$env:ANDROID_AVD_HOME\$Avd.ini") { return }
  $image = $SystemImages | Where-Object { Test-Path ("$env:ANDROID_HOME\" + ($_ -replace ';', '\')) } | Select-Object -First 1
  if (-not $image) { throw 'No x86_64 system image installed; run setup-env.' }
  New-Item -ItemType Directory -Force $env:ANDROID_AVD_HOME | Out-Null
  'no' | & "$env:ANDROID_HOME\cmdline-tools\latest\bin\avdmanager.bat" create avd -n $Avd -k $image -d pixel_7 -p "$env:ANDROID_AVD_HOME\$Avd.avd"
  if ($LASTEXITCODE -ne 0) { throw 'avdmanager failed' }
  Add-Content "$env:ANDROID_AVD_HOME\$Avd.avd\config.ini" "hw.keyboard=no`r`nhw.ramSize=3072"
}

function Invoke-RepoBash([string[]]$Arguments) {
  Invoke-Checked (Find-GitBash) $Arguments
}

function Test-EmulatorRunning {
  (& adb devices) -match "^emulator-$EmulatorPort\s+device"
}

Set-AndroidEnv
switch ($Command) {
  'setup-env' {
    $free = (Get-PSDrive ($Tools.Substring(0, 1))).Free / 1GB
    Write-Host ("Free on {0}: {1:N1} GB" -f $Tools.Substring(0, 2), $free)
    Install-SdkPackages
    Install-Rust
    Install-MobileMcp
    New-Avd
    $envFile = "$Tools\android-env.ps1"
    $names = 'JAVA_HOME', 'ANDROID_HOME', 'ANDROID_SDK_ROOT', 'ANDROID_NDK_HOME', 'ANDROID_AVD_HOME', 'GRADLE_USER_HOME',
      'RUSTUP_HOME', 'CARGO_HOME', 'RUSTUP_TOOLCHAIN', 'npm_config_cache', 'MOUSSE_RELEASE_DIR', 'PATH'
    $names | ForEach-Object { "`$env:$_ = '$((Get-Item "env:$_").Value -replace "'", "''")'" } | Set-Content $envFile
    Write-Host "Dot-source $envFile to get the same environment in a shell."
    & "$env:ANDROID_HOME\emulator\emulator.exe" -accel-check
  }
  'build' {
    $kind = if ($Arg) { $Arg } else { 'debug' }
    $sw = [Diagnostics.Stopwatch]::StartNew()
    if ($kind -eq 'release') {
      # The release script signs, checks permissions, signature and stripping, then copies
      # Mousse.apk, Mousse.aab and SHA256SUMS.android to MOUSSE_RELEASE_DIR\<version>.
      $env:MOUSSE_ANDROID_SIGNING_PROPERTIES = $SigningProperties
      Invoke-RepoBash @("$Repo/scripts/release-android.sh")
    } else {
      Invoke-RepoBash @("$Repo/scripts/build-android.sh", $kind)
    }
    Write-Host ("Build took {0:N0} s" -f $sw.Elapsed.TotalSeconds)
  }
  'test' {
    if ($Arg -eq 'rust') {
      Push-Location "$Repo\core"
      try { Invoke-Checked cargo @('test', '--locked', '--no-fail-fast') } finally { Pop-Location }
      return
    }
    if (-not (Test-Path "$Repo\android\app\build\rust\kotlin")) { Invoke-RepoBash @("$Repo/scripts/build-android.sh", 'debug') }
    Push-Location "$Repo\android"
    try { Invoke-Checked .\gradlew.bat @(':app:testDebugUnitTest') } finally { Pop-Location }
  }
  'emulator' {
    if ($Stop) { & adb -s "emulator-$EmulatorPort" emu kill; return }
    New-Avd
    if (-not (Test-EmulatorRunning)) {
      $emuArgs = @('-avd', $Avd, '-port', $EmulatorPort, '-no-audio', '-no-boot-anim', '-no-snapshot-save', '-accel', 'auto', '-gpu', 'swiftshader_indirect')
      if (-not $Window) { $emuArgs += '-no-window' }
      Start-Process "$env:ANDROID_HOME\emulator\emulator.exe" -ArgumentList $emuArgs -WindowStyle Hidden `
        -RedirectStandardOutput "$Tools\avd\$Avd.log" -RedirectStandardError "$Tools\avd\$Avd.err.log"
    }
    $serial = "emulator-$EmulatorPort"
    Invoke-Checked adb @('-s', $serial, 'wait-for-device')
    $deadline = (Get-Date).AddMinutes(5)
    while ((& adb -s $serial shell getprop sys.boot_completed 2>$null) -ne '1') {
      if ((Get-Date) -gt $deadline) { throw "Emulator did not boot; see $Tools\avd\$Avd.log" }
      Start-Sleep -Seconds 2
    }
    Write-Host "Booted $serial. Set `$env:ANDROID_SERIAL='$serial' when a phone is also attached."
  }
  'install' {
    $apk = "$Repo\android\app\build\outputs\apk\debug\app-debug.apk"
    if (-not (Test-Path $apk)) { throw 'Build first: scripts\android.ps1 build' }
    Invoke-Checked adb @('install', '-r', $apk)
    Invoke-Checked adb @('shell', 'am', 'start', '-n', "$AppId/$AppId.MainActivity")
  }
  'shot' {
    $file = if ($Arg) { $Arg } else { "$Tools\shots\android-$(Get-Date -Format yyyyMMdd-HHmmss).png" }
    New-Item -ItemType Directory -Force (Split-Path -Parent ([IO.Path]::GetFullPath($file))) | Out-Null
    Invoke-Checked adb @('shell', 'screencap', '-p', '/sdcard/mousse-shot.png')
    Invoke-Checked adb @('pull', '/sdcard/mousse-shot.png', $file)
    & adb shell rm /sdcard/mousse-shot.png | Out-Null
    Write-Host $file
  }
}
