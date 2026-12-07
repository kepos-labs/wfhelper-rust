param(
    [Parameter(Mandatory)]
    [string]$OutDir
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$public = Join-Path $PSScriptRoot 'fixtures/public'
$fixtures = @(Get-Content (Join-Path $public 'live-rust-manifest.json') -Raw | ConvertFrom-Json)
$source = $fixtures | Where-Object file -eq 'real-full-4p-fps.png'
$sourcePath = Join-Path $public $source.file
$output = (New-Item -ItemType Directory -Force $OutDir).FullName
$manifest = @(
    foreach ($fixture in $fixtures) {
        @{ file = (Join-Path $public $fixture.file); expected = $fixture.expected }
    }
)

# Cover the OCR title region on the verified 1920 × 1080 public frame.
$titleLeft = @(470, 714, 958, 1202)
foreach ($column in 0, 1, 3) {
    $image = [Drawing.Bitmap]::new($sourcePath)
    try {
        if ($image.Width -ne 1920 -or $image.Height -ne 1080) {
            throw 'Unexpected dimensions for real-full-4p-fps.png'
        }
        $graphics = [Drawing.Graphics]::FromImage($image)
        try {
            $graphics.FillRectangle([Drawing.Brushes]::Black, ($titleLeft[$column] - 3), 410, 240, 50)
        } finally {
            $graphics.Dispose()
        }
        $name = 'public-masked-{0}.png' -f ($column + 1)
        $image.Save((Join-Path $output $name), [Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $image.Dispose()
    }
    $expected = @($source.expected)
    $expected[$column] = $null
    $manifest += @{ file = $name; expected = $expected }
}

# Without readings in two columns, the title-only detector must abstain.
$image = [Drawing.Bitmap]::new($sourcePath)
try {
    $graphics = [Drawing.Graphics]::FromImage($image)
    try {
        foreach ($column in 1, 2) {
            $graphics.FillRectangle([Drawing.Brushes]::Black, ($titleLeft[$column] - 3), 410, 240, 50)
        }
    } finally {
        $graphics.Dispose()
    }
    $name = 'public-masked-pair.png'
    $image.Save((Join-Path $output $name), [Drawing.Imaging.ImageFormat]::Png)
} finally {
    $image.Dispose()
}
$manifest += @{ file = $name; expected = @() }

# A small vertical displacement checks whether a valid reward title survives
# capture/crop drift while its three neighboring cards remain untouched.
$image = [Drawing.Bitmap]::new($sourcePath)
$shiftedTitle = $image.Clone([Drawing.Rectangle]::new($titleLeft[2], 413, 234, 44), [Drawing.Imaging.PixelFormat]::Format32bppArgb)
try {
    $graphics = [Drawing.Graphics]::FromImage($image)
    try {
        $graphics.FillRectangle([Drawing.Brushes]::Black, ($titleLeft[2] - 3), 410, 240, 50)
        $graphics.DrawImageUnscaled($shiftedTitle, $titleLeft[2], 425)
    } finally {
        $graphics.Dispose()
    }
    $name = 'public-title-shifted-down.png'
    $image.Save((Join-Path $output $name), [Drawing.Imaging.ImageFormat]::Png)
} finally {
    $shiftedTitle.Dispose()
    $image.Dispose()
}
$manifest += @{ file = $name; expected = @($source.expected); recovered_columns = @(3) }

# Restore real three-player title pixels at their original coordinates.
$reconstructed = 'reconstructed-real-3p.png'
$titleCrops = @(Get-ChildItem (Join-Path $PSScriptRoot 'fixtures/slot-crops') -Filter '3_players_*.png')
if ($titleCrops.Count -ne 3) { throw 'Expected three original title crops' }
$image = [Drawing.Bitmap]::new(1920, 1080)
try {
    $graphics = [Drawing.Graphics]::FromImage($image)
    $card = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(146, 138, 138))
    try {
        $graphics.Clear([Drawing.Color]::FromArgb(24, 16, 16))
        foreach ($left in 599, 843, 1087) {
            $graphics.FillRectangle($card, $left, 243, 234, 167)
        }
        foreach ($file in $titleCrops) {
            if ($file.Name -notmatch '_title_(\d+)x(\d+)_') {
                throw "Missing coordinates for $($file.Name)"
            }
            $left = [int]$Matches[1]
            $top = [int]$Matches[2]
            $title = [Drawing.Image]::FromFile($file.FullName)
            try {
                $graphics.DrawImageUnscaled($title, $left, $top)
            } finally {
                $title.Dispose()
            }
        }
        $image.Save((Join-Path $output $reconstructed), [Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $card.Dispose()
        $graphics.Dispose()
    }
} finally {
    $image.Dispose()
}
$manifest += @{
    file = $reconstructed
    expected = @(
        '/Lotus/Types/Recipes/Components/FormaBlueprint'
        '/Lotus/Types/Recipes/WarframeRecipes/CalibanPrimeHelmetBlueprint'
        '/Lotus/Types/Recipes/Weapons/WeaponParts/NautilusPrimeSystems'
    )
}

$manifestPath = Join-Path $output 'manifest.json'
[IO.File]::WriteAllText($manifestPath, ($manifest | ConvertTo-Json -Depth 4))
Write-Output $manifestPath
