# Windows. Pass the exported [{id,en,fr}] labels to generate a replay manifest
# for measures_live_reward_corpus. Use a separate output directory per mode.
param(
    [Parameter(Mandatory)][string]$OutDir,
    [Parameter(Mandatory)][string]$Labels,
    [ValidateSet('Matrix','Catalog','Stress','Holdout')][string]$Mode = 'Matrix'
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$OutDir = [IO.Directory]::CreateDirectory($OutDir).FullName
$all = @(Get-Content -LiteralPath $Labels -Encoding UTF8 -Raw | ConvertFrom-Json | ForEach-Object { $_ })
if (!$all.Count -or ($all | Where-Object { !$_.id -or !$_.en })) {
    throw 'Missing reward identifier or English title.'
}

function New-RewardFrame([int]$width, [int]$height, [int]$percent, $cards, [string]$language, [int]$offset) {
    $file = "$language-${width}x${height}-$percent-$($cards.Count)-$offset.png"
    # Anchor the 1080p reference artwork to the center of the letterboxed game area.
    $scale = [Math]::Min($width / 1920, $height / 1080) * $percent / 100
    $top = [int]($height / 2 - 316 * $scale)
    $bottom = [int]($height / 2 - 78 * $scale)
    $bar = [int]($height / 2 - 62 * $scale)
    $cardWidth = [int](234 * $scale)
    $centers = @()
    $bmp = [Drawing.Bitmap]::new($width, $height)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $ink = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(255,244,175))
    $font = [Drawing.Font]::new('Segoe UI', (17 * $scale), [Drawing.FontStyle]::Regular, [Drawing.GraphicsUnit]::Pixel)
    try {
        $g.TextRenderingHint = [Drawing.Text.TextRenderingHint]::AntiAliasGridFit
        $g.Clear([Drawing.Color]::FromArgb(81,78,82))
        for ($i = 0; $i -lt $cards.Count; $i++) {
            $center = [int]($width / 2 + (2 * $i - $cards.Count + 1) * 122 * $scale)
            $centers += $center
            $x = [int]($center - $cardWidth / 2)
            $g.FillRectangle([Drawing.Brushes]::MidnightBlue, $x, $top, $cardWidth, ($bottom - $top))
            if ($Mode -in 'Stress','Holdout') {
                # Alternate bright and dark backgrounds within the title, keeping real card edges.
                $area = [Drawing.Rectangle]::new($x,$top,$cardWidth,($bottom - $top))
                $glare = [Drawing.Drawing2D.LinearGradientBrush]::new(
                    $area,[Drawing.Color]::MidnightBlue,[Drawing.Color]::FromArgb(225,213,156),
                    [single](180 * ($i % 2)))
                try { $g.FillRectangle($glare,$area) } finally { $glare.Dispose() }
            }
            $g.DrawRectangle([Drawing.Pens]::PaleGoldenrod, $x, $top, $cardWidth, ($bottom - $top))
            $g.FillRectangle([Drawing.Brushes]::Silver, $x, ($bar - [int]$scale), $cardWidth, [int](3 * $scale))

            $title = $cards[$i].$language
            $lines = @($title)
            if ($g.MeasureString($title,$font).Width -gt $cardWidth - 4) {
                $spaces = [regex]::Matches($title,' ') | Sort-Object { [Math]::Abs($_.Index - $title.Length / 2) }
                if ($spaces) {
                    $cut = @($spaces)[0].Index
                    $lines = @($title.Substring(0,$cut), $title.Substring($cut+1))
                }
            }
            $y = $bottom - (4 + 20 * $lines.Count) * $scale
            foreach ($line in $lines) {
                $lineWidth = $g.MeasureString($line,$font).Width
                $fit = [Math]::Min(1.0, ($cardWidth - 4) / $lineWidth)
                $g.TranslateTransform($center, $y)
                $g.ScaleTransform($fit, 1)
                $g.DrawString($line, $font, $ink, (-$lineWidth / 2), 0)
                $g.ResetTransform()
                $y += 20 * $scale
            }
        }
        $bmp.Save((Join-Path $OutDir $file), [Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $font.Dispose()
        $ink.Dispose()
        $g.Dispose()
        $bmp.Dispose()
    }
    @{file=$file; expected=@($cards.id); expected_centers=$centers; frame_size=@($width,$height); card_bottom=$bottom}
}

$manifest = foreach ($language in 'en','fr') {
    $items = @($all | Where-Object { $_.$language } | Sort-Object id)
    if ($language -eq 'fr' -and $Mode -eq 'Catalog') {
        $extra = @(foreach ($missing in $all | Where-Object { !$_.fr }) {
            if (!$missing.aliases.Count) { throw "No French title or fallback for $($missing.id)" }
            foreach ($alias in $missing.aliases) {
                [pscustomobject]@{ id=$missing.id; fr=$alias }
            }
        })
        Write-Output "$($items.Count) translated labels and $($extra.Count) fallback aliases" | Out-Host
        $items += $extra
    }
    if (!$items.Count) { throw "No titles for $language" }
    if ($Mode -in 'Stress','Holdout') {
        $heights = if ($Mode -eq 'Stress') { 540,720,1080 } else { 600,648,720 }
        $offsets = if ($Mode -eq 'Stress') { 0,40,80,120 } else { 12,60,92,156 }
        foreach ($height in $heights) {
            foreach ($offset in $offsets) {
                $cards = foreach ($i in 0..3) { $items[($offset+$i) % $items.Count] }
                New-RewardFrame ([int]($height * 16 / 9)) $height 100 $cards $language $offset
            }
        }
        continue
    }
    if ($Mode -eq 'Catalog') {
        for ($offset = 0; $offset -lt $items.Count; $offset += 4) {
            $cards = foreach ($i in 0..3) { $items[($offset+$i) % $items.Count] }
            New-RewardFrame 1920 1080 100 $cards $language $offset
        }
        continue
    }
    # Keep the titles constant across sizes to isolate layout regressions.
    $sample = @($items | Sort-Object { [Math]::Abs($_.$language.Length - 18) },id | Select-Object -First 4)
    foreach ($height in 720,1080,1440,2160) {
        foreach ($aspect in (16/9),(16/10),(21/9),(32/9)) {
            $width = [int]($height * $aspect)
            $scales = if ($height -eq 1440 -and $width -eq 2560) { 100,90,80 } else { 100 }
            foreach ($percent in $scales) {
                foreach ($count in 1..4) {
                    $cards = @(for ($i=0; $i -lt $count; $i++) { $sample[$i % $sample.Count] })
                    New-RewardFrame $width $height $percent $cards $language 0
                }
            }
        }
    }
}
[IO.File]::WriteAllText((Join-Path $OutDir 'manifest.json'), (ConvertTo-Json -InputObject @($manifest) -Depth 4))
Write-Output "$($manifest.Count) $Mode screens in $OutDir"
