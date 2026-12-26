param([string]$ImagePath, [switch]$Release, [switch]$LaunchLatest, [switch]$BuildOnly)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
$resolvedImage = if ($ImagePath) { (Resolve-Path -LiteralPath $ImagePath).Path } else { $null }

# Include names and contents so deletions and Git checkouts also invalidate the build.
function Get-ReleaseFingerprint([switch]$SourceOnly) {
    $files = Get-ChildItem -File -Recurse -LiteralPath 'lib', 'hook', 'assets', 'windows/runner', '../core/src'
    $files += Get-Item -LiteralPath 'pubspec.yaml', 'pubspec.lock', 'windows/CMakeLists.txt',
        'windows/flutter/CMakeLists.txt', '../core/Cargo.toml', '../core/Cargo.lock',
        '../core/rust-toolchain.toml', $PSCommandPath, "$PSScriptRoot/windows-plugin-links.ps1"
    if (!$SourceOnly) { $files += Get-ChildItem -File -Recurse -LiteralPath $releaseDir }
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        $lines = foreach ($file in ($files | Sort-Object FullName)) {
            $stream = [IO.File]::OpenRead($file.FullName)
            try {
                $name = $file.FullName.Replace($releaseDir, 'release').Replace($projectRoot, 'project')
                $name + '=' + [Convert]::ToBase64String($hash.ComputeHash($stream))
            } finally {
                $stream.Dispose()
            }
        }
        [Convert]::ToBase64String($hash.ComputeHash([Text.Encoding]::UTF8.GetBytes(($lines -join "|"))))
    } finally {
        $hash.Dispose()
    }
}

function Start-PixelStrictRelease {
    if ($BuildOnly) { return }
    $argsForApp = @{}
    if ($resolvedImage) { $argsForApp.ArgumentList = '"' + $resolvedImage + '"' }
    Start-Process -FilePath $exe -WorkingDirectory $releaseDir @argsForApp
}

$priorToolchain, $priorFlutter, $priorPath = $env:RUSTUP_TOOLCHAIN, $env:FLUTTER_ROOT, $env:Path
Push-Location (Join-Path $projectRoot 'app')
try {
    $runner = Join-Path $PWD 'build/windows/x64/runner'
    $stamp = Join-Path $runner 'pixelstrict.sha256'
    # A verified side-by-side bundle can be installed while Release is still running.
    $appVersion = (Select-String '^version: ([0-9.+]+)$' pubspec.yaml).Matches[0].Groups[1].Value
    foreach ($folder in "Release-$appVersion", 'Release') {
        $releaseDir = Join-Path $runner $folder
        $exe = Join-Path $releaseDir 'pixelstrict.exe'
        if (($LaunchLatest -or $BuildOnly) -and (Test-Path -LiteralPath $exe) -and
            (Test-Path -LiteralPath $stamp) -and (Test-Path -LiteralPath 'pubspec.lock') -and
            ((Get-Content -LiteralPath $stamp -Raw).Trim() -ceq (Get-ReleaseFingerprint))) {
            Write-Host 'PixelStrict release is up to date.'
            Start-PixelStrictRelease
            return
        }
    }
    $env:RUSTUP_TOOLCHAIN = (Select-String '^channel = "(.+)"' ../core/rust-toolchain.toml).Matches[0].Groups[1].Value
    $version = (Select-String "flutter: '>=([0-9.]+)'" pubspec.yaml).Matches[0].Groups[1].Value
    $sdk = Join-Path $env:USERPROFILE "development/flutter-$version"
    if (Test-Path -LiteralPath "$sdk/bin/flutter.bat") {
        $env:FLUTTER_ROOT = $sdk
        $env:Path = "$sdk\bin;$priorPath"
    }
    Get-Command flutter -ErrorAction Stop | Out-Null
    $pubResult = & {
        # Windows PowerShell turns redirected native stderr into error records.
        # Inspect the exit code ourselves, including the known symlink failure.
        $ErrorActionPreference = 'Continue'
        $pubArgs = @('pub', 'get')
        if ($LaunchLatest -or $BuildOnly) { $pubArgs += '--enforce-lockfile' }
        $log = & flutter @pubArgs 2>&1
        [pscustomobject]@{ Output = $log; ExitCode = $LASTEXITCODE }
    }
    $pubOutput = $pubResult.Output
    $pubExitCode = $pubResult.ExitCode
    $pubOutput | ForEach-Object { Write-Host $_ }
    $pubText = $pubOutput | Out-String
    # Allow only Flutter's known symlink-privilege failure after resolution.
    # Other failures must not launch with stale dependency metadata.
    if ($pubExitCode -ne 0 -and -not (
        $pubText.Contains('Got dependencies!') -and
        $pubText.Contains('Building with plugins requires symlink support.') -and
        (Test-Path -LiteralPath '.dart_tool/package_config.json') -and
        (Test-Path -LiteralPath '.flutter-plugins-dependencies')
    )) {
        throw "Flutter pub get failed (exit $pubExitCode)."
    }
    & (Join-Path $PSScriptRoot 'windows-plugin-links.ps1')
    if ($LaunchLatest -or $BuildOnly) {
        $source = Get-ReleaseFingerprint -SourceOnly
        & flutter build windows --release --no-pub
        if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $exe)) {
            throw 'PixelStrict build failed. Run scripts/run-windows.ps1 -BuildOnly for details.'
        }
        if ($source -cne (Get-ReleaseFingerprint -SourceOnly)) {
            throw 'The source changed during the build. Please launch again.'
        }
        Get-ReleaseFingerprint | Set-Content -LiteralPath $stamp -Encoding ascii
        Start-PixelStrictRelease
        return
    }
    $flutterArgs = @('run', '-d', 'windows', '--no-pub')
    if ($Release) { $flutterArgs += '--release' }
    if ($resolvedImage) { $flutterArgs += "--dart-entrypoint-args=$resolvedImage" }
    & flutter @flutterArgs
    if ($LASTEXITCODE -ne 0) { throw 'Flutter run failed.' }
} catch {
    if ($LaunchLatest -and !$BuildOnly) {
        (New-Object -ComObject WScript.Shell).Popup($_.Exception.Message, 0, 'PixelStrict', 16) | Out-Null
    }
    throw
} finally {
    Pop-Location
    $env:RUSTUP_TOOLCHAIN, $env:FLUTTER_ROOT, $env:Path = $priorToolchain, $priorFlutter, $priorPath
}
