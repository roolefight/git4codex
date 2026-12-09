# Deterministic native rasterization of desktop/assets/app.svg geometry.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$assetRoot = Join-Path (Split-Path $PSScriptRoot -Parent) 'desktop/assets'
$frames = foreach ($size in @(16,20,24,32,40,48,64,128,256)) {
    $bitmap = New-Object Drawing.Bitmap $size,$size
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $graphics.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $graphics.ScaleTransform($size/64.0,$size/64.0)
    $background = New-Object Drawing.SolidBrush ([Drawing.ColorTranslator]::FromHtml('#3574f0'))
    $pen = New-Object Drawing.Pen ([Drawing.Color]::White),4
    $pen.StartCap = $pen.EndCap = [Drawing.Drawing2D.LineCap]::Round
    $tile = New-Object Drawing.Drawing2D.GraphicsPath
    $tile.AddArc(2,2,26,26,180,90); $tile.AddArc(36,2,26,26,270,90)
    $tile.AddArc(36,36,26,26,0,90); $tile.AddArc(2,36,26,26,90,90); $tile.CloseFigure()
    $graphics.FillPath($background,$tile)
    $graphics.DrawLine($pen,22,18,22,46)
    $branch = New-Object Drawing.Drawing2D.GraphicsPath
    $branch.AddLine(42,18,42,26); $branch.AddBezier(42,26,42,34,22,32,22,42)
    $graphics.DrawPath($pen,$branch)
    foreach ($point in @(@(22,18),@(22,46),@(42,18))) {
        $graphics.FillEllipse($background,($point[0]-5),($point[1]-5),10,10)
        $graphics.DrawEllipse($pen,($point[0]-5),($point[1]-5),10,10)
    }
    $stream = New-Object IO.MemoryStream
    $bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
    $bytes = $stream.ToArray()
    if ($size -eq 256) { [IO.File]::WriteAllBytes((Join-Path $assetRoot 'app.png'),$bytes) }
    [pscustomobject]@{ Size=$size; Bytes=$bytes }
    $stream.Dispose(); $branch.Dispose(); $tile.Dispose(); $pen.Dispose(); $background.Dispose(); $graphics.Dispose(); $bitmap.Dispose()
}
$stream = New-Object IO.MemoryStream
$writer = New-Object IO.BinaryWriter $stream
$writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$frames.Count)
$offset = 6 + 16 * $frames.Count
foreach ($frame in $frames) {
    $dimension = if ($frame.Size -eq 256) { 0 } else { $frame.Size }
    $writer.Write([byte]$dimension); $writer.Write([byte]$dimension); $writer.Write([uint16]0)
    $writer.Write([uint16]1); $writer.Write([uint16]32)
    $writer.Write([uint32]$frame.Bytes.Length); $writer.Write([uint32]$offset)
    $offset += $frame.Bytes.Length
}
foreach ($frame in $frames) { $writer.Write([byte[]]$frame.Bytes) }
[IO.File]::WriteAllBytes((Join-Path $assetRoot 'app.ico'),$stream.ToArray())
$writer.Dispose(); $stream.Dispose()
Write-Output 'Generated app.png and app.ico from the app.svg geometry.'
