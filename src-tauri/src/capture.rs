//! On-demand Windows virtual desktop preview. Only called by an approved watch
//! with a live local indicator. No screen data is retained between requests.
use anyhow::{ensure, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use jpeg_encoder::{ColorType, Encoder};
use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    System::StationsAndDesktops::*,
    UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    },
};

struct Desktop(HDC);
impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            ReleaseDC(null_mut(), self.0);
        }
    }
}

// A top-down DIB with four bytes per pixel. Never expose the mapped buffer to
// other threads. Delete the DC before the bitmap to deselect it on all exits.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    pixels: *mut u8,
    width: i32,
    height: i32,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}
impl Surface {
    fn new(width: i32, height: i32) -> Result<Self> {
        ensure!(
            (1..=4096).contains(&width) && (1..=2160).contains(&height),
            "无效的预览尺寸"
        );
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            ensure!(!dc.is_null(), "无法创建设备上下文");
            let mut surface = Self {
                dc,
                bitmap: null_mut(),
                pixels: null_mut(),
                width,
                height,
            };
            let mut bits = null_mut();
            surface.bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            ensure!(
                !surface.bitmap.is_null() && !bits.is_null(),
                "无法创建画面缓冲区"
            );
            ensure!(
                !SelectObject(dc, surface.bitmap).is_null(),
                "无法初始化画面"
            );
            surface.pixels = bits.cast();
            // Desktop gaps and monitors removed during a frame must stay black.
            surface.pixels.write_bytes(0, (width * height * 4) as usize);
            Ok(surface)
        }
    }

    fn encode(&self) -> Result<String> {
        let data = unsafe {
            ensure!(GdiFlush() != 0, "无法读取预览画面");
            std::slice::from_raw_parts(self.pixels, (self.width * self.height * 4) as usize)
        };
        for quality in [82, 60, 42] {
            let mut jpeg = Vec::new();
            Encoder::new(&mut jpeg, quality).encode(
                data,
                self.width as u16,
                self.height as u16,
                ColorType::Bgra,
            )?;
            if jpeg.len() <= 1_490_000 {
                return Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)));
            }
        }
        anyhow::bail!("预览画面过大")
    }
}

fn dimensions(width: i32, height: i32) -> Result<(i32, i32)> {
    ensure!(width > 0 && height > 0, "未找到可用的显示器");
    let scale = (1920.0 / width as f64).min(1080.0 / height as f64).min(1.0);
    Ok((
        ((width as f64 * scale).round() as i32).max(1),
        ((height as f64 * scale).round() as i32).max(1),
    ))
}

// Do not switch desktops or capture while Windows shows a secure desktop.
fn interactive() -> bool {
    unsafe {
        let desk = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if desk.is_null() {
            return false;
        }
        let mut name = [0u16; 256];
        let mut size = 0;
        let ok = GetUserObjectInformationW(
            desk,
            UOI_NAME,
            name.as_mut_ptr().cast(),
            size_of_val(&name) as u32,
            &mut size,
        );
        CloseDesktop(desk);
        ok != 0
            && String::from_utf16_lossy(
                &name[..name.iter().position(|&v| v == 0).unwrap_or(name.len())],
            )
            .eq_ignore_ascii_case("default")
    }
}

fn preview(dc: HDC, x: i32, y: i32, width: i32, height: i32, rop: ROP_CODE) -> Result<String> {
    let (w, h) = dimensions(width, height)?;
    let surface = Surface::new(w, h)?;
    unsafe {
        ensure!(
            SetStretchBltMode(surface.dc, HALFTONE) != 0
                && SetBrushOrgEx(surface.dc, 0, 0, null_mut()) != 0,
            "无法初始化画面缩放"
        );
        ensure!(
            StretchBlt(surface.dc, 0, 0, w, h, dc, x, y, width, height, rop) != 0,
            "无法读取桌面画面"
        );
    }
    surface.encode()
}

// Isolated integration tests use a two-panel memory DC, never the user's display.
fn pattern() -> Result<String> {
    let src = Surface::new(2560, 960)?;
    unsafe {
        ensure!(
            PatBlt(src.dc, 1280, 0, 1280, 960, WHITENESS) != 0,
            "测试画面初始化失败"
        );
    }
    preview(src.dc, 0, 0, 2560, 960, SRCCOPY)
}

pub(crate) fn frame() -> Result<String> {
    if cfg!(test)
        || (std::env::var_os("DWP_HOME").is_some()
            && std::env::var_os("DWP_TEST_CAPTURE").is_some())
    {
        return pattern();
    }
    ensure!(interactive(), "桌面不可用或已锁定，分享已停止");
    let result = unsafe {
        let desktop = Desktop(GetDC(null_mut()));
        ensure!(!desktop.0.is_null(), "无法访问当前桌面");
        preview(
            desktop.0,
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
            SRCCOPY | CAPTUREBLT,
        )?
    };
    ensure!(interactive(), "桌面已切换，分享已停止");
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_preview_scaling_and_encoding() -> Result<()> {
        assert!(dimensions(0, 720).is_err());
        assert_eq!(dimensions(640, 480)?, (640, 480));
        assert_eq!(dimensions(5120, 1440)?, (1920, 540));
        assert_eq!(dimensions(1080, 3840)?, (304, 1080));
        let frame = frame()?;
        let jpeg = STANDARD.decode(frame.strip_prefix("data:image/jpeg;base64,").unwrap())?;
        assert!(jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9]));
        Ok(())
    }
}
