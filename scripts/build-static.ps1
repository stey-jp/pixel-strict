# Build a standalone Windows x64 C archive, separate from Cargo's multi-output build.
param([string]$ObjCopy)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '../core')
try {
    & cargo rustc --locked --lib --profile compact --crate-type staticlib --target-dir target
    if ($LASTEXITCODE) { throw 'Static library build failed.' }
    $archive = (Resolve-Path 'target/compact/pixelstrict_core.lib').Path
    $out = New-Item -ItemType Directory -Path 'target/static' -Force
    if (!$ObjCopy) {
        $ndk = Join-Path $env:LOCALAPPDATA 'Android/Sdk/ndk/*/toolchains/llvm/prebuilt/windows-x86_64/bin'
        $ObjCopy = Get-Item "$ndk/llvm-objcopy.exe" -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (!$vs) { throw 'Visual Studio C++ x64 tools are required.' }
    Import-Module "$vs\Common7\Tools\Microsoft.VisualStudio.DevShell.dll"
    Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
    Set-Location 'target/compact'
    $members = & lib.exe /nologo /list $archive
    if ($LASTEXITCODE) { throw 'Cannot inspect the archive.' }
    # Fat LTO emits a self-contained object on x64. Keep the Windows import
    # objects, and verify all references before publishing the reduced archive.
    $remove = $members | Where-Object { $_ -match 'compiler_builtins' }
    $objects = @()
    if ($ObjCopy) {
        foreach ($member in ($members | Where-Object { $_ -like 'pixelstrict_core*.o' })) {
            & lib.exe /nologo /out:original.obj "/extract:$member" $archive
            if ($LASTEXITCODE) { throw 'Object extraction failed.' }
            $object = "pixelstrict-$($objects.Count).obj"
            & $ObjCopy --strip-debug original.obj $object
            if ($LASTEXITCODE) { throw 'Debug section removal failed.' }
            $objects += $object
            $remove += $member
        }
    }
    $remove | ForEach-Object { '/REMOVE:"' + $_ + '"' } | Set-Content -Encoding ascii 'remove.rsp'
    & lib.exe /nologo /out:packed.lib '@remove.rsp' $archive @objects
    if ($LASTEXITCODE) { throw 'Archive packing failed.' }
    & link.exe /nologo /ignore:4001 /dll /machine:x64 /opt:noref /include:ps_convert /out:link-test.dll packed.lib kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib msvcrt.lib ucrt.lib vcruntime.lib
    if ($LASTEXITCODE) { throw 'Static link verification failed.' }
    Copy-Item -LiteralPath 'packed.lib' -Destination "$out\pixelstrict_core.lib"
    Get-Item -LiteralPath "$out\pixelstrict_core.lib" | Format-List FullName, Length
} finally {
    Pop-Location
}
