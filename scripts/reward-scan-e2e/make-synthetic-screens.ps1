# Synthetic 1920x1080 relic reward screens on FIXED_REWARD_LAYOUTS[4] geometry.
# Three variants: clean, wrap-clipped (second name line falls below the title
# crop), bright strip behind slot 4. Invoked by run-check.cjs; Windows-only.
param([string]$OutDir, [switch]$TauriLanguages, [string]$Catalog)

Add-Type -AssemblyName System.Drawing

$W = 1920
$H = 1080
$slotX = @(470, 714, 958, 1202)
$slotY = 243
$slotW = 234
$titleY = 413
$titleH = 44

$names = @(
    @("Vadarya Prime Stock"),
    @("Perigale Prime Blueprint"),
    @("Pangolin Prime Handle"),
    @("Yareli Prime Chassis", "Blueprint")
)

function New-RewardScreen {
    param([string]$Path, [bool]$ClipSecondLine, [bool]$BrightSlot4)

    $bmp = New-Object Drawing.Bitmap($W, $H)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.TextRenderingHint = [Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $g.Clear([Drawing.Color]::FromArgb(16, 16, 24))

    $artBrush = New-Object Drawing.SolidBrush([Drawing.Color]::FromArgb(138, 138, 146))
    $stripBrush = New-Object Drawing.SolidBrush([Drawing.Color]::FromArgb(21, 21, 28))
    $goldBrush = New-Object Drawing.SolidBrush([Drawing.Color]::FromArgb(200, 168, 75))
    $textBrush = New-Object Drawing.SolidBrush([Drawing.Color]::FromArgb(240, 240, 240))
    $font = New-Object Drawing.Font("Segoe UI", 17, [Drawing.FontStyle]::Regular, [Drawing.GraphicsUnit]::Pixel)

    for ($i = 0; $i -lt 4; $i++) {
        $x = $slotX[$i]
        $g.FillRectangle($artBrush, $x, $slotY, $slotW, ($titleY - $slotY - 3))
        if ($BrightSlot4 -and $i -eq 3) {
            $g.FillRectangle($goldBrush, $x, ($titleY - 3), $slotW, ($titleH + 14))
        } else {
            $g.FillRectangle($stripBrush, $x, ($titleY - 3), $slotW, ($titleH + 14))
        }

        $lines = $names[$i]
        if ($lines.Count -eq 1) {
            $size = $g.MeasureString($lines[0], $font)
            $g.DrawString($lines[0], $font, $textBrush, ($x + (($slotW - $size.Width) / 2)), ($titleY + 11))
        } else {
            $size1 = $g.MeasureString($lines[0], $font)
            $g.DrawString($lines[0], $font, $textBrush, ($x + (($slotW - $size1.Width) / 2)), ($titleY + 2))
            $size2 = $g.MeasureString($lines[1], $font)
            $tx2 = $x + (($slotW - $size2.Width) / 2)
            if ($ClipSecondLine) {
                $g.DrawString($lines[1], $font, $textBrush, $tx2, ($titleY + $titleH + 6))
            } else {
                $g.DrawString($lines[1], $font, $textBrush, $tx2, ($titleY + 22))
            }
        }
    }

    foreach ($resource in $artBrush,$stripBrush,$goldBrush,$textBrush,$font,$g) { $resource.Dispose() }
    $bmp.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

if ($Catalog) {
    # Generate a replay manifest for measures_live_reward_corpus from a local public snapshot.
    # Each distinct title is drawn independently of its expected catalogue identifier.
    $ErrorActionPreference = 'Stop'
    $data = Get-Content -LiteralPath $Catalog -Raw -Encoding UTF8 | ConvertFrom-Json
    $items = @($data.relics | ForEach-Object { $_.rewards } | ForEach-Object { $_.item } |
        Sort-Object uniqueName -Unique)
    if (!$items.Count -or ($items | Where-Object { !$_.uniqueName -or !$_.name })) { throw 'Invalid catalogue' }
    $manifest = for ($offset = 0; $offset -lt $items.Count; $offset += 4) {
        $names = @()
        $expected = @()
        for ($slot = 0; $slot -lt 4; $slot++) {
            $item = $items[($offset + $slot) % $items.Count]
            $expected += $item.uniqueName
            $title = $item.name
            $split = $title.LastIndexOf(' ', [int]($title.Length / 2))
            if ($title.Length -gt 22 -and $split -gt 0) {
                $names += ,@($title.Substring(0,$split), $title.Substring($split+1))
            } else { $names += ,@($title) }
        }
        $file = "catalog-$offset.png"
        New-RewardScreen (Join-Path $OutDir $file) $false $false
        @{ file = $file; expected = $expected }
    }
    [IO.File]::WriteAllText((Join-Path $OutDir 'manifest.json'), (ConvertTo-Json -InputObject @($manifest) -Depth 4))
    return
}

New-RewardScreen -Path (Join-Path $OutDir "synthetic-clean.png") -ClipSecondLine $false -BrightSlot4 $false
New-RewardScreen -Path (Join-Path $OutDir "synthetic-clipped-wrap.png") -ClipSecondLine $true -BrightSlot4 $false
New-RewardScreen -Path (Join-Path $OutDir "synthetic-bright-slot4.png") -ClipSecondLine $false -BrightSlot4 $true
if ($TauriLanguages) {
    $names = @(
        @("Sch$([char]0xE9)ma de Rhino Prime"),
        @("Sch$([char]0xE9)ma de Mag Prime"),
        @("Aucun objet"),
        @("Texte sans correspondance")
    )
    New-RewardScreen -Path (Join-Path $OutDir "synthetic-fr.png") -ClipSecondLine $false -BrightSlot4 $false
    $names = @(
        @("Rhino Prime Blueprint"),
        @("Mag Prime Blueprint"),
        @("No item"),
        @("Unrecognized text")
    )
    New-RewardScreen -Path (Join-Path $OutDir "synthetic-en.png") -ClipSecondLine $false -BrightSlot4 $false
}
Write-Output "synthetic screens written to $OutDir"
