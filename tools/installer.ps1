# Builds the installer and, with -Try, installs, updates and removes oedess for real. Needs Inno Setup and an interactive session.
param([string]$Exe = 'target/release/oedess.exe', [switch]$Try)

$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([\d.]+)"').Groups[1].Value
$failures = 0
function Check($name, $ok) {
    Write-Host ("{0}  {1}" -f $(if ($ok) { 'ok    ' } else { 'FAILED' }), $name)
    if (-not $ok) { $script:failures++ }
}
function Run($file, $arguments) {
    $r = Start-Process $file -ArgumentList $arguments -PassThru
    if (-not $r.WaitForExit(90000)) { $r | Stop-Process -Force; return 'timeout' }
    $r.ExitCode
}

$iscc = @("$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles) | ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is missing: choco install innosetup' }
& $iscc /Qp "/DVersion=$version" "/DExe=$Exe" installer\oedess.iss
if ($LASTEXITCODE) { throw 'the installer does not compile' }
$setup = (Resolve-Path "target\installer\oedess-$version-setup.exe").Path
Write-Host ("installer: {0:N1} MB, program: {1:N1} MB" -f ((Get-Item $setup).Length / 1MB), ((Get-Item $Exe).Length / 1MB))
Check 'the program carries its version' ((Get-Item $Exe).VersionInfo.ProductVersion -eq $version)
if (-not $Try) { exit $failures }

$app = "$env:LOCALAPPDATA\Programs\oedess\oedess.exe"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\oedess.lnk"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$env:TEMP\oedess-setup.log`""
function Autostart { (Get-ItemProperty $run -ErrorAction SilentlyContinue).oedess }

Check 'installs' ((Run $setup ($quiet + '/TASKS=autostart')) -eq 0)
Check 'the program and its shortcut are there' ((Test-Path $app) -and (Test-Path $link))
Check 'it will start with Windows' ((Autostart) -eq "`"$app`"")

$first = Start-Process $app -PassThru
Start-Sleep 5
Check 'the installed program runs' (-not $first.HasExited)
Check 'updates while it runs' ((Run $setup $quiet) -eq 0)
Start-Sleep 4
$now = @(Get-Process oedess -ErrorAction SilentlyContinue | Where-Object Path -eq $app)
Check 'the old copy has left and the new one has taken over' ($first.HasExited -and $now.Count -gt 0)

# What it does by itself once a new version has come: a copy of it runs the installer, or changes the file of the portable one.
$old = $now | Select-Object -First 1
$copy = "$env:TEMP\oedess-renew-test.exe"; Copy-Item $Exe $copy -Force
$code = Run $copy @('--renew', 'installed', "`"$setup`"", "`"$app`"", $old.Id)
Start-Sleep 3
$now = @(Get-Process oedess -ErrorAction SilentlyContinue | Where-Object Path -eq $app)
Check 'puts a new version in place by itself' ($code -eq 0 -and $old.HasExited -and $now.Count -gt 0)

Check 'removes itself while it runs' ((Run "$env:LOCALAPPDATA\Programs\oedess\unins000.exe" @('/VERYSILENT', '/SUPPRESSMSGBOXES')) -eq 0)
for ($i = 0; $i -lt 10 -and (Test-Path $app); $i++) { Start-Sleep 1 }
Check 'nothing is left running' (-not (Get-Process oedess -ErrorAction SilentlyContinue))
Check 'nothing is left behind but the configuration' (-not (Test-Path $app) -and -not (Test-Path $link) -and -not (Autostart) -and (Test-Path "$env:APPDATA\oedess\config.toml"))

$spot = "$env:TEMP\oedess-portable"
New-Item -ItemType Directory -Force "$spot\new" | Out-Null
Copy-Item $Exe "$spot\oedess.exe" -Force; Copy-Item $Exe "$spot\new\oedess.exe" -Force
$first = Start-Process "$spot\oedess.exe" -PassThru
Start-Sleep 5
$code = Run $copy @('--renew', 'portable', "`"$spot\new\oedess.exe`"", "`"$spot\oedess.exe`"", $first.Id)
Start-Sleep 4
$now = @(Get-Process oedess -ErrorAction SilentlyContinue | Where-Object Path -eq "$spot\oedess.exe")
Check 'the portable one changes places with the new one' ($code -eq 0 -and $first.HasExited -and $now.Count -gt 0)
Run "$spot\oedess.exe" @('--quit') | Out-Null
Start-Sleep 2
Check 'and leaves when asked' (-not (Get-Process oedess -ErrorAction SilentlyContinue | Where-Object Path -eq "$spot\oedess.exe"))

if ($failures) { Get-Content "$env:TEMP\oedess-setup.log" -Tail 60 | Write-Host; exit 1 }
