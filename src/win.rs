#![allow(non_snake_case, clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type H = isize;
pub type Proc = unsafe extern "system" fn(H, u32, usize, isize) -> isize;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_CHAR: u32 = 0x0102;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSCHAR: u32 = 0x0106;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_SYSCOMMAND: u32 = 0x0112;
pub const WM_MENUCHAR: u32 = 0x0120;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const EN_CHANGE: usize = 0x0300;
pub const EN_SETFOCUS: usize = 0x0100;
pub const EN_KILLFOCUS: usize = 0x0200;
pub const EM_GETSEL: u32 = 0x00B0;
pub const EM_SETSEL: u32 = 0x00B1;
pub const EM_POSFROMCHAR: u32 = 0x00D6;
pub const EM_REPLACESEL: u32 = 0x00C2;
pub const EM_SETMARGINS: u32 = 0x00D3;

pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const GWL_STYLE: i32 = -16;
pub const GWLP_WNDPROC: i32 = -4;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_FRAMECHANGED: u32 = 0x0020;
pub const SWP_NOOWNERZORDER: u32 = 0x0200;

pub const VK_TAB: usize = 0x09;
pub const VK_RETURN: usize = 0x0D;
pub const VK_SHIFT: i32 = 0x10;
pub const VK_CONTROL: i32 = 0x11;
pub const VK_ESCAPE: usize = 0x1B;
pub const VK_F10: usize = 0x79;
pub const VK_F11: usize = 0x7A;
pub const MK_LBUTTON: usize = 0x0001;
pub const SC_KEYMENU: usize = 0xF100;
pub const SRCCOPY: u32 = 0x00CC_0020;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct WNDCLASSW {
    pub style: u32,
    pub proc: Proc,
    pub cls_extra: i32,
    pub wnd_extra: i32,
    pub instance: H,
    pub icon: H,
    pub cursor: H,
    pub background: H,
    pub menu: *const u16,
    pub class: *const u16,
}

#[repr(C)]
#[derive(Default)]
pub struct MSG {
    pub hwnd: H,
    pub message: u32,
    pub wparam: usize,
    pub lparam: isize,
    pub time: u32,
    pub pt: POINT,
    pub private: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct PAINTSTRUCT {
    pub hdc: H,
    pub erase: i32,
    pub rc: RECT,
    pub restore: i32,
    pub inc: i32,
    pub reserved: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
pub struct BITMAPINFOHEADER {
    pub size: u32,
    pub width: i32,
    pub height: i32,
    pub planes: u16,
    pub bit_count: u16,
    pub compression: u32,
    pub size_image: u32,
    pub xppm: i32,
    pub yppm: i32,
    pub clr_used: u32,
    pub clr_important: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct BITMAPINFO {
    pub header: BITMAPINFOHEADER,
    pub colors: [u32; 1],
}

#[repr(C)]
#[derive(Default)]
pub struct WINDOWPLACEMENT {
    pub length: u32,
    pub flags: u32,
    pub show: u32,
    pub min: POINT,
    pub max: POINT,
    pub normal: RECT,
}

#[repr(C)]
#[derive(Default)]
pub struct MONITORINFO {
    pub size: u32,
    pub monitor: RECT,
    pub work: RECT,
    pub flags: u32,
}

#[repr(C)]
pub struct MINMAXINFO {
    pub reserved: POINT,
    pub max_size: POINT,
    pub max_pos: POINT,
    pub min_track: POINT,
    pub max_track: POINT,
}

#[repr(C)]
pub struct TRACKMOUSEEVENT {
    pub size: u32,
    pub flags: u32,
    pub hwnd: H,
    pub hover: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> H;
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(wc: *const WNDCLASSW) -> u16;
    pub fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32,
                           w: i32, h: i32, parent: H, menu: H, instance: H, param: *mut c_void) -> H;
    pub fn DefWindowProcW(hwnd: H, msg: u32, wp: usize, lp: isize) -> isize;
    pub fn CallWindowProcW(prev: isize, hwnd: H, msg: u32, wp: usize, lp: isize) -> isize;
    pub fn GetMessageW(msg: *mut MSG, hwnd: H, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const MSG) -> i32;
    pub fn DispatchMessageW(msg: *const MSG) -> isize;
    pub fn PostQuitMessage(code: i32);
    pub fn LoadCursorW(instance: H, name: usize) -> H;
    pub fn SetCursor(cursor: H) -> H;
    pub fn InvalidateRect(hwnd: H, rect: *const RECT, erase: i32) -> i32;
    pub fn BeginPaint(hwnd: H, ps: *mut PAINTSTRUCT) -> H;
    pub fn EndPaint(hwnd: H, ps: *const PAINTSTRUCT) -> i32;
    pub fn GetDC(hwnd: H) -> H;
    pub fn ReleaseDC(hwnd: H, dc: H) -> i32;
    pub fn SetFocus(hwnd: H) -> H;
    pub fn GetFocus() -> H;
    pub fn SetCapture(hwnd: H) -> H;
    pub fn ReleaseCapture() -> i32;
    pub fn SendMessageW(hwnd: H, msg: u32, wp: usize, lp: isize) -> isize;
    pub fn GetWindowTextW(hwnd: H, buf: *mut u16, max: i32) -> i32;
    pub fn GetWindowTextLengthW(hwnd: H) -> i32;
    pub fn SetWindowTextW(hwnd: H, text: *const u16) -> i32;
    pub fn SetWindowLongPtrW(hwnd: H, index: i32, value: isize) -> isize;
    pub fn GetWindowLongW(hwnd: H, index: i32) -> i32;
    pub fn SetWindowLongW(hwnd: H, index: i32, value: i32) -> i32;
    pub fn SetWindowPos(hwnd: H, after: H, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    pub fn GetWindowPlacement(hwnd: H, p: *mut WINDOWPLACEMENT) -> i32;
    pub fn SetWindowPlacement(hwnd: H, p: *const WINDOWPLACEMENT) -> i32;
    pub fn MonitorFromWindow(hwnd: H, flags: u32) -> H;
    pub fn GetMonitorInfoW(monitor: H, info: *mut MONITORINFO) -> i32;
    pub fn ScreenToClient(hwnd: H, p: *mut POINT) -> i32;
    pub fn TrackMouseEvent(t: *mut TRACKMOUSEEVENT) -> i32;
    pub fn SetProcessDPIAware() -> i32;
    pub fn ShowWindow(hwnd: H, cmd: i32) -> i32;
    pub fn AdjustWindowRect(rect: *mut RECT, style: u32, menu: i32) -> i32;
    pub fn MoveWindow(hwnd: H, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    pub fn GetKeyState(key: i32) -> i16;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateDIBSection(dc: H, bmi: *const BITMAPINFO, usage: u32, bits: *mut *mut c_void,
                            section: H, offset: u32) -> H;
    pub fn CreateCompatibleDC(dc: H) -> H;
    pub fn SelectObject(dc: H, obj: H) -> H;
    pub fn DeleteObject(obj: H) -> i32;
    pub fn BitBlt(dc: H, x: i32, y: i32, w: i32, h: i32, src: H, sx: i32, sy: i32, rop: u32) -> i32;
    pub fn CreateFontW(h: i32, w: i32, esc: i32, orient: i32, weight: i32, italic: u32, under: u32,
                       strike: u32, charset: u32, out: u32, clip: u32, quality: u32, pitch: u32,
                       face: *const u16) -> H;
    pub fn SetTextColor(dc: H, color: u32) -> u32;
    pub fn SetBkColor(dc: H, color: u32) -> u32;
    pub fn SetBkMode(dc: H, mode: i32) -> i32;
    pub fn TextOutW(dc: H, x: i32, y: i32, text: *const u16, len: i32) -> i32;
    pub fn CreateSolidBrush(color: u32) -> H;
    pub fn GetDeviceCaps(dc: H, index: i32) -> i32;
    pub fn GdiFlush() -> i32;
    pub fn GetTextExtentPoint32W(dc: H, text: *const u16, len: i32, size: *mut SIZE) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(hwnd: H, attr: u32, value: *const c_void, size: u32) -> i32;
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}
