/// Emphasize bright lettering relative to its local background while retaining
/// antialiased edges. Input is a tightly packed BGRA title crop.
pub(super) fn normalize(pixels: &mut [u8], width: usize) {
    let count = pixels.len() / 4;
    if width == 0 || count == 0 || count % width != 0 || pixels.len() % 4 != 0 {
        return;
    }
    let height = count / width;
    let radius = (height / 5).clamp(5, 24);
    let stride = width + 1;
    let mut sums = vec![0_u64; stride * (height + 1)];
    for (y, row) in pixels.chunks_exact_mut(width * 4).enumerate() {
        let mut sum = 0;
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let luma = (29 * u16::from(p[0]) + 150 * u16::from(p[1]) + 77 * u16::from(p[2])) >> 8;
            p[0] = luma as u8;
            sum += u64::from(luma);
            sums[(y + 1) * stride + x + 1] = sums[y * stride + x + 1] + sum;
        }
    }
    for (y, row) in pixels.chunks_exact_mut(width * 4).enumerate() {
        let top = y.saturating_sub(radius);
        let bottom = (y + radius + 1).min(height);
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let left = x.saturating_sub(radius);
            let right = (x + radius + 1).min(width);
            let sum = sums[bottom * stride + right] + sums[top * stride + left]
                - sums[bottom * stride + left] - sums[top * stride + right];
            let mean = (sum / ((bottom - top) * (right - left)) as u64) as i32;
            let gray = (240 - 3 * (i32::from(p[0]) - mean)).clamp(0, 255) as u8;
            p.copy_from_slice(&[gray, gray, gray, 255]);
        }
    }
}
