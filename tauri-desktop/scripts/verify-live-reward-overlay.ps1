[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$TracePath,
    [Parameter(Mandatory)][string]$PanelsPath,
    [Parameter(Mandatory)][int]$GameProcessId,
    [AllowEmptyString()][string[]]$ExpectedReward,
    [switch]$RequireClose,
    [switch]$RequirePickerReopen
)

$ErrorActionPreference = 'Stop'
$events = @(Get-Content -LiteralPath $TracePath -Encoding utf8 | ConvertFrom-Json)
$display = $events | Where-Object { $_.event -eq 'outcome' -and $_.data.trigger -eq 'journal' -and $_.data.outcome -eq 'displayed' } | Select-Object -Last 1
if (-not $display) {
    throw 'No journal-triggered reward display was recorded.'
}

$displayTime = [DateTimeOffset]$display.time
$capture = $events | Where-Object { $_.event -eq 'capture-start' -and [DateTimeOffset]$_.time -le $displayTime } | Select-Object -Last 1
if (-not $capture -or $capture.data.trigger -ne 'journal') {
    throw 'The recorded display has no matching journal capture.'
}
$captureTime = [DateTimeOffset]$capture.time
$attempt = @($events | Where-Object { [DateTimeOffset]$_.time -ge $captureTime -and [DateTimeOffset]$_.time -le $displayTime })
$frame = $attempt | Where-Object { $_.event -eq 'capture-file' } | Select-Object -Last 1
$layout = $attempt | Where-Object { $_.event -eq 'ocr-selected-layout' } | Select-Object -Last 1
if (-not $frame -or $frame.data.error -or -not $layout -or $layout.data.slots -notin (1..4)) {
    throw 'The capture file or the selected OCR layout is missing.'
}
if ($layout.data.slots -ne $layout.data.recognized.Count) {
    throw 'The OCR result does not preserve its original number of slots.'
}

if ($PSBoundParameters.ContainsKey('ExpectedReward')) {
    if ($ExpectedReward.Count -ne $layout.data.slots) {
        throw 'The expected reward list must include every slot, including blanks.'
    }
    for ($i = 0; $i -lt $ExpectedReward.Count; $i++) {
        if ([string]$layout.data.recognized[$i] -cne $ExpectedReward[$i]) {
            throw ('OCR reward differs from the expected title in slot {0}.' -f ($i + 1))
        }
    }
}

$bitmap = [IO.File]::ReadAllBytes($frame.data.path)
if ($bitmap.Length -ne $frame.data.bytes -or $bitmap.Length -lt 26 -or $bitmap[0] -ne 66 -or $bitmap[1] -ne 77) {
    throw 'The OCR bitmap is missing or incomplete.'
}
$width = [BitConverter]::ToInt32($bitmap, 18)
$height = [Math]::Abs([BitConverter]::ToInt32($bitmap, 22))
$expectedSlots = @(for ($i = 0; $i -lt $layout.data.slots; $i++) {
    if ($layout.data.recognized[$i]) { $i }
})
if ($expectedSlots.Count -eq 0) { throw 'No OCR reward was identified.' }

$observations = @(Get-Content -LiteralPath $PanelsPath -Encoding utf8 | ConvertFrom-Json)
$visible = $observations | Where-Object {
    [DateTimeOffset]$_.time -ge [DateTimeOffset]$layout.time -and
    [DateTimeOffset]$_.time -le $displayTime.AddSeconds(1) -and
    @($_.panels | Where-Object Visible).Count -eq $expectedSlots.Count
}
$close = $events | Where-Object {
    [DateTimeOffset]$_.time -gt $displayTime -and $_.event -eq 'journal-signal' -and $_.data.signal -eq 'Closed'
} | Select-Object -First 1
$reopen = $null
if ($RequirePickerReopen) {
    $pickerClosed = $events | Where-Object {
        [DateTimeOffset]$_.time -gt $displayTime -and
        $_.event -eq 'journal-signal' -and $_.data.signal -eq 'PickerClosed'
    } | Select-Object -First 1
    if (-not $pickerClosed) {
        throw 'No relic-picker cancellation (PickerClosed) was recorded after the reward display.'
    }
    $pickerClosedTime = [DateTimeOffset]$pickerClosed.time
    $pickerOpened = $events | Where-Object {
        [DateTimeOffset]$_.time -gt $pickerClosedTime -and
        $_.event -eq 'journal-signal' -and $_.data.signal -like 'PickerOpened*'
    } | Select-Object -First 1
    if (-not $pickerOpened) {
        throw 'No relic-picker reopening (PickerOpened) was recorded after cancellation.'
    }
    $pickerOpenedTime = [DateTimeOffset]$pickerOpened.time
    $closedSample = $observations | Where-Object {
        [DateTimeOffset]$_.time -ge $pickerClosedTime -and
        [DateTimeOffset]$_.time -lt $pickerOpenedTime -and
        $_.foregroundProcessId -eq $GameProcessId -and
        @($_.panels | Where-Object Visible).Count -eq 0
    } | Select-Object -First 1
    $reopen = $observations | Where-Object {
        [DateTimeOffset]$_.time -ge $pickerOpenedTime -and
        [DateTimeOffset]$_.time -le $pickerOpenedTime.AddSeconds(3) -and
        $_.foregroundProcessId -eq $GameProcessId -and
        @($_.panels | Where-Object Visible).Count -gt 0
    } | Select-Object -First 1
    if (-not $closedSample) {
        throw 'PickerClosed was traced, but panels were not observed hidden while the game kept focus.'
    }
    if (-not $reopen) {
        throw 'PickerOpened was traced, but no overlay panel became visible while the game kept focus.'
    }
}
$cardScale = if ($layout.data.card_scale) { [double]$layout.data.card_scale } else { 1.0 }
$rectangles = $layout.data.card_rectangles
$firstCardLeft = @(0.439, 0.3755, 0.312, 0.245)[$layout.data.slots - 1]
$canvasWidth = [Math]::Min($width, $height * (16 / 9))
$canvasHeight = [Math]::Min($height, $width * (9 / 16))
foreach ($observation in $visible) {
    $client = $observation.gameClient
    if ($observation.foregroundProcessId -ne $GameProcessId -or
        $client.Width -ne $width -or $client.Height -ne $height) { continue }

    $top = $client.Top + [Math]::Round(($height - $canvasHeight) / 2 + (0.5 - 0.01 * $cardScale) * $canvasHeight)
    if ($rectangles.Count -eq $layout.data.slots) {
        $bottom = ($rectangles | Measure-Object -Property bottom -Maximum).Maximum
        $top = $client.Top + $bottom + [Math]::Round(0.047 * $canvasHeight * $cardScale)
    }
    $panels = @($observation.panels | Where-Object Visible | Sort-Object Left)
    $placements = @(for ($i = 0; $i -lt $expectedSlots.Count; $i++) {
        $slot = $expectedSlots[$i]
        $center = $client.Left + ($width - $canvasWidth) / 2 + (0.5 + ($firstCardLeft + $slot * 0.127 + 0.061 - 0.5) * $cardScale) * $canvasWidth
        if ($rectangles.Count -eq $layout.data.slots) {
            $card = $rectangles[$slot]
            $center = $client.Left + ($card.left + $card.right) / 2
        }
        $panel = $panels[$i]
        if ([Math]::Abs($panel.Left + $panel.Width / 2 - $center) -le 3 -and
            [Math]::Abs($panel.Top - $top) -le 2 -and
            ($panel.ExtendedStyle -band 0x08000020) -eq 0x08000020) {
            [pscustomobject]@{ slot = $slot + 1; recognized = $layout.data.recognized[$slot]; left = $panel.Left; top = $panel.Top }
        }
    })
    if ($placements.Count -eq $expectedSlots.Count) {
        $closedInForeground = $false
        if ($close) {
            $closeTime = [DateTimeOffset]$close.time
            $closedInForeground = [bool]($observations | Where-Object {
                [DateTimeOffset]$_.time -ge $closeTime -and
                [DateTimeOffset]$_.time -le $closeTime.AddSeconds(1) -and
                $_.foregroundProcessId -eq $GameProcessId -and
                @($_.panels | Where-Object Visible).Count -eq 0
            } | Select-Object -First 1)
        }
        if ($RequireClose -and -not $closedInForeground) {
            throw 'The panels were aligned, but their closure while the game kept focus was not observed.'
        }
        [pscustomobject]@{
            capture = $frame.data.path
            foreground = $GameProcessId
            slots = $layout.data.slots
            placements = $placements
            titleComparison = $PSBoundParameters.ContainsKey('ExpectedReward')
            closedInForeground = $closedInForeground
            pickerReopened = [bool]$reopen
        }
        return
    }
}
throw 'No matching foreground observation placed all visible panels under their original slots.'
