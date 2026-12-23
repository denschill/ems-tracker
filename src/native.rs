use image::RgbaImage;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, Security::Cryptography::*, System::Threading::*,
    UI::WindowsAndMessaging::*,
};
pub fn protect(data: &mut [u8], encrypt: bool) -> Option<Vec<u8>> {
    unsafe {
        let src = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_mut_ptr(),
        };
        let mut dst = std::mem::zeroed();
        let ok = if encrypt {
            CryptProtectData(&src, null(), null(), null(), null(), 1, &mut dst)
        } else {
            CryptUnprotectData(&src, null_mut(), null(), null(), null(), 1, &mut dst)
        };
        if ok == 0 {
            return None;
        }
        let out = std::slice::from_raw_parts(dst.pbData, dst.cbData as usize).to_vec();
        LocalFree(dst.pbData.cast());
        Some(out)
    }
}
pub fn game() -> Option<(isize, [i32; 4])> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = 1024;
        let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(proc);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
        let name = path.rsplit('\\').next()?;
        if !(name.starts_with("gta5") || name.contains("majestic") || name == "ragemp_v.exe") {
            return None;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let mut r = std::mem::zeroed();
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) == 0
            || GetWindowRect(hwnd, &mut r) == 0
        {
            return None;
        }
        let m = mi.rcMonitor;
        if r.left > m.left + 3
            || r.top > m.top + 3
            || r.right < m.right - 3
            || r.bottom < m.bottom - 3
        {
            return None;
        }
        Some((
            hwnd as isize,
            [m.left, m.top, m.right - m.left, m.bottom - m.top],
        ))
    }
}
pub fn grab(handle: isize, area: [i32; 4]) -> Option<RgbaImage> {
    capture(handle, area, SRCCOPY)
}
pub fn after_present(handle: isize, area: [i32; 4]) -> Option<RgbaImage> {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmFlush() -> i32;
    }
    unsafe {
        DwmFlush();
    }
    capture(handle, area, SRCCOPY | CAPTUREBLT)
}
fn capture(handle: isize, [x, y, w, h]: [i32; 4], rop: u32) -> Option<RgbaImage> {
    unsafe {
        if GetForegroundWindow() as isize != handle || w <= 0 || h <= 0 {
            return None;
        }
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        let prev = SelectObject(mem, bitmap);
        let ok = BitBlt(mem, 0, 0, w, h, dc, x, y, rop);
        SelectObject(mem, prev);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = 40;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut buf = vec![0; (w * h * 4) as usize];
        let lines = GetDIBits(
            mem,
            bitmap,
            0,
            h as u32,
            buf.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        DeleteObject(bitmap);
        DeleteDC(mem);
        ReleaseDC(null_mut(), dc);
        if ok == 0 || lines != h || GetForegroundWindow() as isize != handle {
            return None;
        }
        for p in buf.chunks_exact_mut(4) {
            p.swap(0, 2);
            p[3] = 255
        }
        RgbaImage::from_raw(w as u32, h as u32, buf)
    }
}
pub fn single() -> bool {
    unsafe {
        let name: Vec<u16> = "UMSTrackerLocal\0".encode_utf16().collect();
        let lock = CreateMutexW(null(), 0, name.as_ptr());
        !lock.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

// Ask the shell for Documents so redirected folders work too.
pub fn documents() -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetFolderPathW(
            owner: *mut std::ffi::c_void,
            folder: i32,
            token: *mut std::ffi::c_void,
            flags: u32,
            path: *mut u16,
        ) -> i32;
    }
    let mut path = [0u16; 260];
    let hr = unsafe { SHGetFolderPathW(null_mut(), 5, null_mut(), 0, path.as_mut_ptr()) };
    if hr != 0 {
        return None;
    }
    let len = path.iter().position(|&v| v == 0)?;
    let root = std::path::PathBuf::from(std::ffi::OsString::from_wide(&path[..len]));
    root.is_absolute().then_some(root)
}
#[cfg(test)]
mod folder_test {
    #[test]
    fn documents_path() {
        let root = super::documents().expect("Documents folder is unavailable");
        assert!(root.is_absolute());
        if let Some(expected) = std::env::var_os("EMS_TEST_DOCUMENTS") {
            assert_eq!(root, std::path::PathBuf::from(expected));
        }
    }
}
