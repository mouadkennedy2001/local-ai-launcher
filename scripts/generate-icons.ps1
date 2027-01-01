# Generates crisp PNG icons and a multi-size PNG-in-ICO file for Tauri bundling.
# Run on Windows PowerShell 5.1+ / PowerShell 7 with System.Drawing available.
param(
    [string]$OutputDir = (Join-Path $PSScriptRoot '..\crates\aster-desktop\icons')
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$OutputDir = [System.IO.Path]::GetFullPath($OutputDir)
New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null

function New-IconBitmap([int]$size) {
    $scale = 4
    $s = $size * $scale
    $bmp = New-Object System.Drawing.Bitmap($s, $s)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.Clear([System.Drawing.Color]::Transparent)

    # Adwaita blue rounded tile
    $r = [int]($s * 0.22)
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddArc(0, 0, $r, $r, 180, 90)
    $path.AddArc($s - $r, 0, $r, $r, 270, 90)
    $path.AddArc($s - $r, $s - $r, $r, $r, 0, 90)
    $path.AddArc(0, $s - $r, $r, $r, 90, 90)
    $path.CloseFigure()
    $brush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 53, 132, 228))
    $g.FillPath($brush, $path)

    # White 4-point Aster spark + small terminal chevron (crisp geometry, no text)
    $cx = $s / 2.0
    $cy = $s / 2.0
    $outer = $s * 0.29
    $inner = $s * 0.085
    $star = New-Object System.Drawing.Drawing2D.GraphicsPath
    $points = @()
    for ($i = 0; $i -lt 8; $i++) {
        $angle = ($i * [Math]::PI / 4.0) - ([Math]::PI / 2.0)
        $rad = if ($i % 2 -eq 0) { $outer } else { $inner }
        $points += [System.Drawing.PointF]::new($cx + [float]($rad * [Math]::Cos($angle)), $cy + [float]($rad * [Math]::Sin($angle)))
    }
    $star.AddPolygon($points)
    $white = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
    $g.FillPath($white, $star)

    $small = New-Object System.Drawing.Bitmap($size, $size)
    $sg = [System.Drawing.Graphics]::FromImage($small)
    $sg.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $sg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $sg.DrawImage($bmp, 0, 0, $size, $size)

    $g.Dispose(); $brush.Dispose(); $white.Dispose(); $path.Dispose(); $star.Dispose(); $bmp.Dispose(); $sg.Dispose()
    return $small
}

function Save-Png([System.Drawing.Bitmap]$bmp, [string]$path) {
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
}

$png32 = New-IconBitmap 32
$png128 = New-IconBitmap 128
$png256 = New-IconBitmap 256
Save-Png $png32 (Join-Path $OutputDir '32x32.png')
Save-Png $png128 (Join-Path $OutputDir '128x128.png')
Save-Png $png256 (Join-Path $OutputDir '128x128@2x.png')

# Build a PNG-in-ICO container with 16/32/48/64/256 frames.
$sizes = @(16, 32, 48, 64, 256)
$bitmaps = @{}
foreach ($sz in $sizes) { $bitmaps[$sz] = if ($sz -eq 256) { $png256 } elseif ($sz -eq 128) { $png128 } else { New-IconBitmap $sz } }
$ms = New-Object System.IO.MemoryStream
foreach ($sz in $sizes) {
    $frame = New-Object System.IO.MemoryStream
    $bitmaps[$sz].Save($frame, [System.Drawing.Imaging.ImageFormat]::Png)
    $bitmaps[$sz + 1000] = $frame.ToArray()
    $frame.Dispose()
}
$w = New-Object System.IO.BinaryWriter($ms)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + (16 * $sizes.Count)
foreach ($sz in $sizes) {
    $bytes = $bitmaps[$sz + 1000]
    $w.Write([byte]($sz -band 0xFF))      # width (0 means 256)
    $w.Write([byte]($sz -band 0xFF))      # height
    $w.Write([byte]0)                     # color count
    $w.Write([byte]0)                     # reserved
    $w.Write([uint16]1)                   # color planes
    $w.Write([uint16]32)                  # bits per pixel
    $w.Write([uint32]$bytes.Length)
    $w.Write([uint32]$offset)
    $offset += $bytes.Length
}
foreach ($sz in $sizes) { $w.Write($bitmaps[$sz + 1000]) }
$w.Flush()
[System.IO.File]::WriteAllBytes((Join-Path $OutputDir 'icon.ico'), $ms.ToArray())
$w.Dispose(); $ms.Dispose()

$svg = @'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" role="img" aria-label="Aster Agent">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#3584e4"/>
      <stop offset="1" stop-color="#1c71d8"/>
    </linearGradient>
  </defs>
  <rect x="4" y="4" width="120" height="120" rx="28" fill="url(#bg)"/>
  <path d="M64 21 L73 55 L107 64 L73 73 L64 107 L55 73 L21 64 L55 55 Z" fill="#ffffff"/>
</svg>
'@
[System.IO.File]::WriteAllText((Join-Path $OutputDir 'icon.svg'), $svg, (New-Object System.Text.UTF8Encoding($false)))

$png32.Dispose(); $png128.Dispose(); $png256.Dispose()
foreach ($sz in $sizes) { if ($bitmaps.ContainsKey($sz) -and -not @(32,128,256).Contains($sz)) { $bitmaps[$sz].Dispose() } }
Write-Host "Generated icons in $OutputDir"
