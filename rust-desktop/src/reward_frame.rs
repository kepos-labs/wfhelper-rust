//! One in-memory image of the foreground Warframe client from the composed desktop.
use crate::overlay::foreground_game;
use std::{mem::size_of, ptr::null_mut, slice};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{
        BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
        GdiFlush, GetDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, RGBQUAD, SRCCOPY,
    },
    UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_R,
        },
        WindowsAndMessaging::{
            GetClientRect, GetSystemMetrics, PeekMessageW, MSG, PM_REMOVE, SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WM_HOTKEY,
        },
    },
};

// Cap the raw BGRA buffer at 64 MiB, including 7680×2160 dual UHD.
const MAX_PIXELS: u64 = 16 * 1024 * 1024;
const BMP_HEADER_SIZE: usize = 14 + 40;
const FOCUS_CHANGED: &str = "Warframe a quitté le premier plan pendant la capture.";

pub struct GameFrame {
    pub anchor: usize,
    pub size: (i32, i32),
    pub bmp: Vec<u8>,
}

/// Thread-bound shortcut. Drops the Windows registration on the polling thread.
pub struct CaptureShortcut(std::marker::PhantomData<std::rc::Rc<()>>);

impl CaptureShortcut {
    const ID: i32 = 1;

    pub fn register() -> Result<Self, String> {
        // A null window routes the key to this thread's message queue.
        if unsafe {
            RegisterHotKey(
                null_mut(),
                Self::ID,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                VK_R.into(),
            )
        } == 0
        {
            return Err(
                "Impossible d’enregistrer Ctrl + Alt + R. Le raccourci est peut-être déjà utilisé."
                    .into(),
            );
        }
        Ok(Self(std::marker::PhantomData))
    }

    pub fn pressed(&self) -> bool {
        let mut message = std::mem::MaybeUninit::<MSG>::uninit();
        let mut pressed = false;
        // Only remove hotkey messages from this dedicated worker's queue.
        while unsafe {
            PeekMessageW(
                message.as_mut_ptr(),
                null_mut(),
                WM_HOTKEY,
                WM_HOTKEY,
                PM_REMOVE,
            )
        } != 0
        {
            pressed |= unsafe { message.assume_init_ref() }.wParam == Self::ID as usize;
        }
        pressed
    }
}

impl Drop for CaptureShortcut {
    fn drop(&mut self) {
        unsafe { UnregisterHotKey(null_mut(), Self::ID) };
    }
}

fn pixel_bytes(width: i32, height: i32) -> Option<usize> {
    if width < 600 || height < 300 {
        return None;
    }
    let pixels = width as u64 * height as u64;
    (pixels <= MAX_PIXELS).then(|| (pixels * 4) as usize)
}

fn encode_bmp(width: i32, height: i32, pixels: &[u8]) -> Vec<u8> {
    let size = BMP_HEADER_SIZE + pixels.len();
    let mut image = Vec::with_capacity(size);
    image.extend_from_slice(b"BM");
    image.extend_from_slice(&(size as u32).to_le_bytes());
    image.extend_from_slice(&0_u32.to_le_bytes()); // Two reserved fields.
    image.extend_from_slice(&(BMP_HEADER_SIZE as u32).to_le_bytes());
    image.extend_from_slice(&40_u32.to_le_bytes()); // BITMAPINFOHEADER size.
    image.extend_from_slice(&width.to_le_bytes());
    image.extend_from_slice(&(-height).to_le_bytes());
    image.extend_from_slice(&1_u16.to_le_bytes()); // Planes.
    image.extend_from_slice(&32_u16.to_le_bytes());
    image.extend_from_slice(&BI_RGB.to_le_bytes());
    image.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
    image.extend_from_slice(&[0; 16]); // Resolution and color usage.
    image.extend_from_slice(pixels);
    image
}

struct ScreenDc(HDC);
impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: balances GetDC on the acquiring thread with the same HWND.
        unsafe { ReleaseDC(null_mut(), self.0) };
    }
}

struct MemoryDc(HDC);
impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: this DC was created by CreateCompatibleDC and is no longer in use.
        unsafe { DeleteDC(self.0) };
    }
}

struct Bitmap(HBITMAP);
impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: the previous selection is restored before the DIB is dropped.
        unsafe { DeleteObject(self.0) };
    }
}

struct Selection(HDC, HGDIOBJ);
impl Drop for Selection {
    fn drop(&mut self) {
        // SAFETY: restores the original object while the memory DC remains valid.
        unsafe { SelectObject(self.0, self.1) };
    }
}

fn client_geometry(window: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: both pointers are valid output storage for the duration of the calls.
    if unsafe { GetClientRect(window, &mut rect) == 0 || ClientToScreen(window, &mut origin) == 0 } {
        return None;
    }
    Some((
        origin.x,
        origin.y,
        rect.right.checked_sub(rect.left)?,
        rect.bottom.checked_sub(rect.top)?,
    ))
}

/// Screen position and extent of the active game client, without capturing pixels.
pub fn foreground_geometry(anchor: usize) -> Option<(i32, i32, i32, i32)> {
    let game = foreground_game()?;
    if game as usize != anchor {
        return None;
    }
    client_geometry(game).filter(|&(_, _, w, h)| w > 0 && h > 0)
}

pub fn capture_foreground_game() -> Result<GameFrame, String> {
    let window = foreground_game().ok_or("Warframe doit être au premier plan.")?;
    let geometry = client_geometry(window).ok_or("Fenêtre de Warframe indisponible.")?;
    let (x, y, width, height) = geometry;
    let length = pixel_bytes(width, height)
        .ok_or("Dimensions de la fenêtre hors limites pour la capture.")?;

    // SAFETY: every handle is checked and then owned by its matching guard.
    // The DIB geometry bounds the slice read after the GDI command is flushed.
    unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let right = left.saturating_add(GetSystemMetrics(SM_CXVIRTUALSCREEN));
        let bottom = top.saturating_add(GetSystemMetrics(SM_CYVIRTUALSCREEN));
        if x < left || y < top || x.saturating_add(width) > right || y.saturating_add(height) > bottom {
            return Err("La zone de Warframe doit être entièrement visible.".into());
        }
        // A DirectX game can expose a stale image through GetDC(window).
        // Copy the same client rectangle from the visible desktop instead.
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return Err("Surface du bureau inaccessible.".into());
        }
        let source = ScreenDc(dc);
        let memory = CreateCompatibleDC(source.0);
        if memory.is_null() {
            return Err("Surface de capture indisponible.".into());
        }
        let memory = MemoryDc(memory);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: length as u32,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [RGBQUAD {
                rgbBlue: 0,
                rgbGreen: 0,
                rgbRed: 0,
                rgbReserved: 0,
            }],
        };
        let mut pixels = null_mut();
        let bitmap = CreateDIBSection(source.0, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
        if bitmap.is_null() {
            return Err("Image de capture indisponible.".into());
        }
        let bitmap = Bitmap(bitmap);
        if pixels.is_null() {
            return Err("Pixels de la capture indisponibles.".into());
        }
        // A clipped source can leave part of the destination untouched.
        // Initialise the whole new DIB before selecting it into the memory DC.
        pixels.cast::<u8>().write_bytes(0, length);
        let previous = SelectObject(memory.0, bitmap.0);
        if previous.is_null() || previous as isize == -1 {
            return Err("Sélection de la surface de capture impossible.".into());
        }
        let _selection = Selection(memory.0, previous);

        if foreground_game() != Some(window) || client_geometry(window) != Some(geometry) {
            return Err(FOCUS_CHANGED.into());
        }
        if BitBlt(memory.0, 0, 0, width, height, source.0, x, y, SRCCOPY) == 0 || GdiFlush() == 0 {
            return Err("Lecture de l’image de Warframe impossible.".into());
        }
        if foreground_game() != Some(window) || client_geometry(window) != Some(geometry) {
            return Err(FOCUS_CHANGED.into());
        }
        let pixels = slice::from_raw_parts(pixels.cast::<u8>(), length);
        let bmp = encode_bmp(width, height, pixels);
        if foreground_game() != Some(window) || client_geometry(window) != Some(geometry) {
            return Err(FOCUS_CHANGED.into());
        }
        Ok(GameFrame {
            anchor: window as usize,
            size: (width, height),
            bmp,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_or_oversized_surfaces_and_accepts_4k() {
        assert_eq!(pixel_bytes(0, 1080), None);
        assert_eq!(pixel_bytes(1920, -1080), None);
        assert_eq!(pixel_bytes(i32::MAX, i32::MAX), None);
        assert_eq!(pixel_bytes(3840, 2160), Some(33_177_600));
        assert_eq!(pixel_bytes(7680, 2160), Some(66_355_200));
        assert_eq!(pixel_bytes(7680, 4320), None);
    }

    #[test]
    fn bmp_preserves_top_down_rows_and_the_pixel_offset() {
        let pixels: Vec<u8> = (0..16).collect();
        let bmp = encode_bmp(2, 2, &pixels);
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(
            u32::from_le_bytes(bmp[2..6].try_into().unwrap()) as usize,
            bmp.len()
        );
        assert_eq!(
            u32::from_le_bytes(bmp[10..14].try_into().unwrap()) as usize,
            BMP_HEADER_SIZE
        );
        assert_eq!(i32::from_le_bytes(bmp[22..26].try_into().unwrap()), -2);
        assert_eq!(&bmp[BMP_HEADER_SIZE..], pixels);
    }
}
