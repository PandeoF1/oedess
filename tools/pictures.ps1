# Draws again the pictures of the documentation and of the site, in both languages, with the renderer of the application itself.
# Nothing of this PC is on them: `--preview` shows a desktop that does not exist.
param([string]$Exe = 'target/release/oedess.exe', [string]$Out = 'docs/img', [long]$Quality = 84, [string[]]$Only)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$jpeg = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq 'image/jpeg'
$with = New-Object Drawing.Imaging.EncoderParameters 1
$with.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), $Quality

$desktop = '--size', '1600x900', '--scene', 'none', '--widgets', 'on', '--pointer', '0.45'
# A smaller screen, drawn larger: panels are what these are about.
$close = '--size', '1200x675', '--scale', '1.334', '--style', 'cristal'
$pictures = [ordered]@{
    ultrawide = '--size', '3440x1440', '--scale', '0.6', '--scene', 'launcher', '--style', 'onde', '--widgets', 'on'
}
foreach ($s in 'cristal', 'aurore', 'onde', 'cupertino', 'ilots') { $pictures[$s] = $desktop + ('--style', $s) }
foreach ($s in 'launcher', 'terminal', 'files', 'music', 'control', 'arrange', 'search', 'calendar', 'cpu', 'bubbles') { $pictures[$s] = $close + ('--scene', $s) }
foreach ($s in 'songs', 'songs-look', 'songs-stage') { $pictures[$s] = '--size', '1280x860', '--scale', '1.25', '--scene', $s }
# The same window in some of its styles, for the site.
foreach ($s in 'glacier', 'lagoon', 'neon', 'midnight') { $pictures["songs-$s"] = '--size', '1280x860', '--scale', '1.25', '--scene', 'songs', '--look', $s }
$pictures['servers'] = '--size', '1280x860', '--scale', '1.25', '--scene', 'servers'
# What goes on beside the dock, on icons that are drops of glass.
$pictures['going'] = '--size', '1600x900', '--style', 'cristal', '--scene', 'timer', '--query', 'going', '--icons', 'lens'
$pictures['snow'] = '--size', '1600x900', '--style', 'cristal', '--scene', 'snow'
$pictures['leaving'] = '--size', '1600x900', '--style', 'cristal', '--scene', 'power'
$pictures['settings'] = '--size', '1600x900', '--style', 'cristal', '--scene', 'settings', '--tab', 'glass'

$png = Join-Path ([IO.Path]::GetTempPath()) "oedess-picture-$PID.png"
foreach ($lang in 'en', 'fr') {
    New-Item -ItemType Directory -Force "$Out/$lang" | Out-Null
    foreach ($name in $pictures.Keys | Where-Object { -not $Only -or $Only -contains $_ }) {
        $drawing = Start-Process $Exe -ArgumentList (@('--preview', "`"$png`"", '--lang', $lang) + $pictures[$name]) -PassThru -Wait -WindowStyle Hidden
        if ($drawing.ExitCode -ne 0) { throw "$name could not be drawn" }
        $image = [Drawing.Image]::FromFile($png)
        $image.Save((Join-Path (Resolve-Path "$Out/$lang") "$name.jpg"), $jpeg, $with)
        $image.Dispose()
    }
}
Remove-Item $png
