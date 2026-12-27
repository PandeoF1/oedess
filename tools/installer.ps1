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

Check 'removes itself while it runs' ((Run "$env:LOCALAPPDATA\Programs\oedess\unins000.exe" @('/VERYSILENT', '/SUPPRESSMSGBOXES')) -eq 0)
for ($i = 0; $i -lt 10 -and (Test-Path $app); $i++) { Start-Sleep 1 }
Check 'nothing is left running' (-not (Get-Process oedess -ErrorAction SilentlyContinue))
Check 'nothing is left behind but the configuration' (-not (Test-Path $app) -and -not (Test-Path $link) -and -not (Autostart) -and (Test-Path "$env:APPDATA\oedess\config.toml"))

if ($failures) { Get-Content "$env:TEMP\oedess-setup.log" -Tail 60 | Write-Host; exit 1 }
