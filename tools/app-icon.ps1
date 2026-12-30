# Draws assets/music.ico or assets/servers.ico: the ring of the logo, and a sound or a pterosaur inside. Needs nothing but Windows.
# `-Sheet`: every size side by side.
param([ValidateSet('music', 'servers')][string]$Name = 'music', [string]$Sheet)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$assets = Join-Path $PSScriptRoot '../assets'
# The outline of the logo, out of the same file.
$d = [regex]::Match((Get-Content "$assets/logo-small.svg" -Raw), '<path d="M([^"]+)Z"').Groups[1].Value
$outline = [System.Drawing.PointF[]]@($d -split 'L' | ForEach-Object { $x, $y = $_ -split ' '; New-Object System.Drawing.PointF ([float]$x), ([float]$y) })

# The pterosaur is the glyph of the interface, out of its own drawing: 24 units wide, lines and curves only.
$wings = [regex]::Match((Get-Content "$PSScriptRoot/../crates/shell/src/gfx/glyphs.rs" -Raw), 'Pterodactyl: \[\s*\("([^"]+)"').Groups[1].Value
function Wings($size, $x, $y) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $k = $size / 24
    foreach ($m in [regex]::Matches($wings, '([MLCZ])([^MLCZ]*)')) {
        $v = @($m.Groups[2].Value.Trim() -split '[ ,]+' | Where-Object { $_ } | ForEach-Object { [float]$_ * $k })
        $to = @(for ($i = 0; $i -lt $v.Count; $i += 2) { New-Object System.Drawing.PointF ($x + $v[$i]), ($y + $v[$i + 1]) })
        switch ($m.Groups[1].Value) {
            'L' { $p.AddLine($at, $to[0]) }
            'C' { $p.AddBezier($at, $to[0], $to[1], $to[2]) }
            'Z' { $p.CloseFigure() }
        }
        if ($to.Count) { $at = $to[-1] }
    }
    $p
}

function Draw($side) {
    # Eight times as large, then brought down in steps of two: nothing Windows offers is as smooth.
    $big = $side * 8
    $b = New-Object System.Drawing.Bitmap $big, $big
    $g = [System.Drawing.Graphics]::FromImage($b)
    $g.SmoothingMode = 'AntiAlias'
    $g.ScaleTransform($big / 1024, $big / 1024)
    $from, $to = (New-Object System.Drawing.PointF 100, 0), (New-Object System.Drawing.PointF 870, 1024)
    $dusk = New-Object System.Drawing.Drawing2D.LinearGradientBrush $from, $to, ([System.Drawing.Color]::White), ([System.Drawing.Color]::White)
    $dusk.WrapMode = 'TileFlipXY'
    $mix = New-Object System.Drawing.Drawing2D.ColorBlend 3
    $mix.Colors = 'ffb36b', 'ff6a4d', 'd92f5c' | ForEach-Object { [System.Drawing.ColorTranslator]::FromHtml("#$_") }
    $mix.Positions = 0, 0.45, 1
    $dusk.InterpolationColors = $mix
    $g.FillPolygon($dusk, $outline)
    # Fewer and thicker where there are few pixels.
    if ($side -le 40) { $r, $w, $bars = 306, 96, @(@(404, 84, 150), @(512, 84, 290), @(620, 84, 190)) }
    else { $r, $w, $bars = 296, 74, @(@(395, 52, 130), @(473, 52, 280), @(551, 52, 196), @(629, 52, 110)) }
    $g.DrawEllipse((New-Object System.Drawing.Pen ([System.Drawing.Color]::White), $w), 512 - $r, 512 - $r, 2 * $r, 2 * $r)
    if ($Name -eq 'servers') {
        $size = if ($side -le 40) { 430 } else { 420 }
        $g.FillPath([System.Drawing.Brushes]::White, (Wings $size (512 - $size / 2) (505 - $size / 2)))
        $bars = @()
    }
    foreach ($bar in $bars) {
        $x, $t, $h = $bar
        $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::White), $t
        $pen.StartCap = $pen.EndCap = 'Round'
        $g.DrawLine($pen, $x, 512 - ($h - $t) / 2, $x, 512 + ($h - $t) / 2)
    }
    $g.Dispose()
    while ($big -gt $side) {
        $big /= 2
        $s = New-Object System.Drawing.Bitmap ([int]$big), ([int]$big)
        $g = [System.Drawing.Graphics]::FromImage($s)
        $g.InterpolationMode, $g.PixelOffsetMode, $g.CompositingMode = 'HighQualityBilinear', 'HighQuality', 'SourceCopy'
        $edge = New-Object System.Drawing.Imaging.ImageAttributes
        $edge.SetWrapMode('TileFlipXY')
        $g.DrawImage($b, (New-Object System.Drawing.Rectangle 0, 0, $big, $big), 0, 0, $b.Width, $b.Height, 'Pixel', $edge)
        $g.Dispose(); $b.Dispose(); $b = $s
    }
    $b
}

# The sizes that Windows asks for between 100 % and 400 %.
$sizes = 16, 20, 24, 32, 40, 48, 64, 96, 128, 256
$pictures = @($sizes | ForEach-Object { Draw $_ })
$data = @($pictures | ForEach-Object { $m = New-Object IO.MemoryStream; $_.Save($m, [System.Drawing.Imaging.ImageFormat]::Png); , $m.ToArray() })
$all = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $all
0, 1, $sizes.Count | ForEach-Object { $w.Write([uint16]$_) }
$at = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $side = [byte]($sizes[$i] % 256)
    $w.Write($side); $w.Write($side); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$data[$i].Length); $w.Write([uint32]$at)
    $at += $data[$i].Length
}
$data | ForEach-Object { $w.Write([byte[]]$_) }
[IO.File]::WriteAllBytes((Join-Path (Resolve-Path $assets) "$Name.ico"), $all.ToArray())
if ($Sheet) {
    $s = New-Object System.Drawing.Bitmap 860, 272
    $g = [System.Drawing.Graphics]::FromImage($s); $g.Clear([System.Drawing.Color]::FromArgb(40, 44, 60)); $x = 8
    foreach ($p in $pictures) { $g.DrawImageUnscaled($p, $x, 8); $x += $p.Width + 10 }
    $s.Save($Sheet)
}
Write-Host "$Name.ico: $($all.Length) bytes, corner alpha $($pictures[-1].GetPixel(0, 0).A)"
