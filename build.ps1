Push-Location $PSScriptRoot
try {
    $tapCpp = Join-Path $PSScriptRoot "tap\AutumnXamlTap.cpp"
    $tapDll = Join-Path $PSScriptRoot "AutumnXamlTap.dll"
    $tapOld = Join-Path $PSScriptRoot "AutumnXamlTap.old.dll"
    $tapTmp = Join-Path $PSScriptRoot "AutumnXamlTap.new.dll"
    $needTap = -not (Test-Path $tapDll)
    if (-not $needTap -and (Test-Path $tapCpp)) {
        $needTap = (Get-Item $tapCpp).LastWriteTime -gt (Get-Item $tapDll).LastWriteTime
    }
    if (Test-Path $tapOld) { Remove-Item $tapOld -Force -ErrorAction SilentlyContinue }
    if ($needTap -and (Test-Path $tapCpp)) {
        $vcvars = "C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat"
        if (Test-Path $vcvars) {
            if (Test-Path $tapTmp) { Remove-Item $tapTmp -Force -ErrorAction SilentlyContinue }
            cmd /c "call `"$vcvars`" >nul && cl /nologo /O2 /MT /EHsc /Fo`"$env:TEMP\tap.obj`" /LD `"$tapCpp`" /Fe:`"$tapTmp`" ole32.lib oleaut32.lib user32.lib /link /IMPLIB:`"$env:TEMP\tap.lib`" /EXPORT:DllGetClassObject,PRIVATE /EXPORT:DllCanUnloadNow,PRIVATE"
            if ($LASTEXITCODE -eq 0 -and (Test-Path $tapTmp)) {
                icacls "$tapTmp" /grant "*S-1-15-2-1:(RX)" /Q | Out-Null
                if (Test-Path $tapDll) { Move-Item -Path $tapDll -Destination $tapOld -Force -ErrorAction SilentlyContinue }
                Move-Item -Path $tapTmp -Destination $tapDll -Force
                Remove-Item $tapOld -Force -ErrorAction SilentlyContinue
                Remove-Item "$env:TEMP\tap.obj","$env:TEMP\tap.lib","$env:TEMP\tap.exp" -Force -ErrorAction SilentlyContinue
            }
        }
    }

    $vcvars = "C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat"
    foreach ($rcBase in @("AutumnDeck", "AutumnWatchdog")) {
        $rcFile = Join-Path $PSScriptRoot "assets\$rcBase.rc"
        $icoFile = Join-Path $PSScriptRoot "assets\AutumnDeck.ico"
        $resFile = Join-Path $PSScriptRoot "assets\$rcBase.res"
        $needRes = (Test-Path $rcFile) -and (Test-Path $icoFile) -and (
            (-not (Test-Path $resFile)) -or
            ((Get-Item $rcFile).LastWriteTime -gt (Get-Item $resFile).LastWriteTime) -or
            ((Get-Item $icoFile).LastWriteTime -gt (Get-Item $resFile).LastWriteTime)
        )
        if ($needRes -and (Test-Path $vcvars)) {
            cmd /c "call `"$vcvars`" >nul && rc /nologo /fo`"$resFile`" `"$rcFile`""
        }
    }

    $ErrorActionPreference = "Continue"
    & cargo build --release --offline 2>&1 | ForEach-Object { "$_" }
    $buildCode = $LASTEXITCODE
    $ErrorActionPreference = "Stop"
    if ($buildCode -ne 0) {
        exit $buildCode
    }

    $built = Join-Path $PSScriptRoot "target\release\AutumnDeck.exe"
    $out = Join-Path $PSScriptRoot "AutumnDeck.exe"
    $old = Join-Path $PSScriptRoot "AutumnDeck.old.exe"
    $wdBuilt = Join-Path $PSScriptRoot "target\release\AutumnWatchdog.exe"
    $wdOut = Join-Path $PSScriptRoot "AutumnWatchdog.exe"
    $wdOld = Join-Path $PSScriptRoot "AutumnWatchdog.old.exe"

    foreach ($pname in @("AutumnDeck", "AutumnTaskbar", "AutumnWatchdog")) {
        $proc = Get-Process $pname -ErrorAction SilentlyContinue
        if ($proc -and ($pname -ne "AutumnWatchdog") -and (Test-Path $out)) {
            try { & $out --quit 2>$null } catch {}
            for ($w = 0; $w -lt 25; $w++) {
                Start-Sleep -Milliseconds 120
                if (-not (Get-Process $pname -ErrorAction SilentlyContinue)) { break }
            }
        }
        if (Get-Process $pname -ErrorAction SilentlyContinue) {
            Get-Process $pname -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
            Start-Sleep -Milliseconds 150
            if (($pname -ne "AutumnWatchdog") -and (Test-Path $out)) {
                try { & $out --restore 2>$null } catch {}
            }
        }
    }

    if (Test-Path $old) { Remove-Item $old -Force -ErrorAction SilentlyContinue }
    if (Test-Path $out) { Move-Item -Path $out -Destination $old -Force }
    Copy-Item -Path $built -Destination $out -Force
    Remove-Item $old -Force -ErrorAction SilentlyContinue

    if (Test-Path $wdBuilt) {
        if (Test-Path $wdOld) { Remove-Item $wdOld -Force -ErrorAction SilentlyContinue }
        if (Test-Path $wdOut) { Move-Item -Path $wdOut -Destination $wdOld -Force }
        Copy-Item -Path $wdBuilt -Destination $wdOut -Force
        Remove-Item $wdOld -Force -ErrorAction SilentlyContinue
    }

    Write-Host "BUILD_OK size=$((Get-Item $out).Length)"
} finally {
    Pop-Location
}
