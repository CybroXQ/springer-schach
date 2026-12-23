# Draws the app icons of the phone app into web\icons.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$dir = Join-Path $PSScriptRoot 'icons'
New-Item -ItemType Directory -Force $dir | Out-Null
foreach ($s in 192, 512) {
    $k = $s / 512.0
    $b = New-Object Drawing.Bitmap $s, $s
    $g = [Drawing.Graphics]::FromImage($b)
    $g.SmoothingMode = 'AntiAlias'
    $g.TextRenderingHint = 'AntiAliasGridFit'
    $g.Clear([Drawing.Color]::FromArgb(27, 28, 30))
    $pts = New-Object 'System.Drawing.PointF[]' 6
    $xy = 256, 48, 432, 112, 412, 320, 256, 464, 100, 320, 80, 112
    for ($i = 0; $i -lt 6; $i++) {
        $pts[$i] = New-Object Drawing.PointF (($xy[2 * $i] * $k), ($xy[2 * $i + 1] * $k))
    }
    $green = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(46, 125, 110))
    $g.FillPolygon($green, $pts)
    $font = New-Object Drawing.Font('Segoe UI Symbol', (250 * $k), [Drawing.FontStyle]::Regular, [Drawing.GraphicsUnit]::Pixel)
    $fmt = New-Object Drawing.StringFormat
    $fmt.Alignment = 'Center'
    $fmt.LineAlignment = 'Center'
    $box = New-Object Drawing.RectangleF(0, 0, $s, (500 * $k))
    $g.DrawString([string][char]0x265E, $font, [Drawing.Brushes]::White, $box, $fmt)
    $b.Save((Join-Path $dir "icon-$s.png"), [Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose()
    $b.Dispose()
}
