/// Sauvola on inverted luminance: bright game lettering becomes dark OCR ink.
pub(super) fn normalize(pixels: &mut [u8], width: usize) {
    let Some(stride) = width.checked_mul(4).filter(|&n| n > 0) else {
        return;
    };
    if pixels.is_empty() || pixels.len() % stride != 0 {
        return;
    }
    let height = pixels.len() / stride;
    let radius = (height / 6).clamp(7, 24);
    let pitch = width + 1;
    // Summed-area tables keep the work per pixel independent of window size.
    let mut sums = vec![[0u64; 2]; pitch * (height + 1)];
    for (y, row) in pixels.chunks_exact_mut(stride).enumerate() {
        let (mut sum, mut squares) = (0, 0);
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let lum = (29 * u32::from(p[0]) + 150 * u32::from(p[1]) + 77 * u32::from(p[2])) >> 8;
            p[0] = 255 - lum as u8;
            let v = u64::from(p[0]);
            sum += v;
            squares += v * v;
            let i = y * pitch + x + 1;
            sums[i + pitch] = [sums[i][0] + sum, sums[i][1] + squares];
        }
    }
    for (y, row) in pixels.chunks_exact_mut(stride).enumerate() {
        let top = y.saturating_sub(radius);
        let bottom = (y + radius + 1).min(height);
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let left = x.saturating_sub(radius);
            let right = (x + radius + 1).min(width);
            let area = ((right - left) * (bottom - top)) as f32;
            let average = |k: usize| {
                let below = sums[bottom * pitch + right][k] - sums[bottom * pitch + left][k];
                let above = sums[top * pitch + right][k] - sums[top * pitch + left][k];
                (below - above) as f32 / area
            };
            let mean = average(0);
            let deviation = (average(1) - mean * mean).max(0.0).sqrt();
            let threshold = mean * (1.0 + 0.2 * (deviation / 128.0 - 1.0));
            let value = if f32::from(p[0]) < threshold { 0 } else { 255 };
            p.copy_from_slice(&[value, value, value, 255]);
        }
    }
}
