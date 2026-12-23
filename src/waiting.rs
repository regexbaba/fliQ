//! Text for the Settings window while WebView2 starts.
//!
//! The first start on a computer prepares a browser profile, which can take
//! several seconds. The page cannot say so because it does not exist yet, so
//! this draws one line straight into the window. Everything runs on the thread
//! of the window, from a timer that the WebView2 start keeps serving.

use crate::config::Theme;
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};
use windows::{
    core::{w, BOOL, HSTRING, PCWSTR},
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush,
            DeleteDC, DeleteObject, DrawTextW, EndPaint, ExcludeClipRect, FillRect, GdiFlush,
            InvalidateRect, SelectObject, SetBkMode, SetDIBitsToDevice, SetTextColor, UpdateWindow,
            ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
            DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT, DT_NOPREFIX, DT_SINGLELINE, FW_NORMAL,
            OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
        },
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, EnumThreadWindows, GetClientRect,
                GetWindow, GetWindowLongPtrW, IsWindowVisible, KillTimer, RegisterClassW, SetTimer,
                SetWindowPos, SystemParametersInfoW, GWL_STYLE, GW_CHILD, HWND_TOP,
                SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, WINDOW_EX_STYLE, WM_ERASEBKGND,
                WM_PAINT, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
            },
        },
    },
};

const CLASS: PCWSTR = w!("fliQ.Waiting");
/// Keeps the text over the window while it is resized.
const FOLLOW: u32 = 100;
/// Time between two pictures while the colours move.
const FRAME: u32 = 30;

/// Colours of the arrow in the logo with their places, as red, green and blue.
const ARROW: [(f32, [f32; 3]); 3] = [
    (0.0, [112.0, 59.0, 255.0]),
    (0.52, BLUE),
    (1.0, [0.0, 209.0, 248.0]),
];
const BLUE: [f32; 3] = [64.0, 136.0, 255.0];
/// One pass over the text and the pause after it, in milliseconds.
const PASS: f32 = 900.0;
const PAUSE: f32 = 250.0;
/// Width of the soft edge, as a part of the text.
const EDGE: f32 = 0.35;

struct Waiting {
    text: String,
    dark: bool,
    timer: usize,
    window: Option<HWND>,
    /// Set when the text appears and animations are on in Windows.
    since: Option<Instant>,
    letters: Option<Letters>,
}

/// How much of each pixel the text covers, for one screen scale.
struct Letters {
    dpi: u32,
    width: i32,
    height: i32,
    cover: Vec<u8>,
}

thread_local! {
    static WAITING: RefCell<Option<Waiting>> = const { RefCell::new(None) };
}

/// Whether the window starts dark.
pub fn dark(theme: Theme) -> bool {
    match theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
            .is_ok_and(|light| light == 0),
    }
}

/// Shows `text` in the window of this thread unless `finish` comes first.
pub fn start(text: String, dark: bool, delay: Duration) {
    finish();
    // SAFETY: the callback runs on this thread and only while the timer lives.
    let timer = unsafe { SetTimer(None, 0, delay.as_millis() as u32, Some(tick)) };
    WAITING.set(Some(Waiting {
        text,
        dark,
        timer,
        window: None,
        since: None,
        letters: None,
    }));
}

/// Takes the text away. The page is there.
pub fn finish() {
    if let Some(waiting) = WAITING.take() {
        // SAFETY: both belong to this thread. A failure means they are gone.
        unsafe {
            let _ = KillTimer(None, waiting.timer);
            if let Some(window) = waiting.window {
                let _ = DestroyWindow(window);
            }
        }
    }
}

unsafe extern "system" fn tick(_: HWND, _: u32, _: usize, _: u32) {
    let Some((text, shown)) =
        WAITING.with_borrow(|w| w.as_ref().map(|w| (w.text.clone(), w.window)))
    else {
        return;
    };
    // SAFETY: Windows checks every handle, and stale ones only fail. No borrow
    // is held here, since these calls can enter `paint`.
    unsafe {
        let Some(host) = host() else { return };
        let mut area = RECT::default();
        if GetClientRect(host, &mut area).is_err() {
            return;
        }
        if let Some(window) = shown {
            let mut own = RECT::default();
            let _ = GetClientRect(window, &mut own);
            // The browser puts its own window in front once it has one.
            if own != area || GetWindow(host, GW_CHILD).ok() != Some(window) {
                let _ = SetWindowPos(
                    window,
                    Some(HWND_TOP),
                    0,
                    0,
                    area.right,
                    area.bottom,
                    SWP_NOACTIVATE,
                );
            }
            if WAITING.with_borrow(|w| w.as_ref().is_some_and(|w| w.since.is_some())) {
                let _ = InvalidateRect(Some(window), None, false);
                let _ = UpdateWindow(window);
            }
            return;
        }
        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        let instance = HINSTANCE(module.0);
        // Fails when the class is there already, which is fine.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        });
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            // Screen readers read the name of the window.
            &HSTRING::from(&text),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            area.right,
            area.bottom,
            Some(host),
            None,
            Some(instance),
            None,
        );
        let Ok(window) = window else { return };
        let _ = SetWindowPos(
            window,
            Some(HWND_TOP),
            0,
            0,
            area.right,
            area.bottom,
            SWP_NOACTIVATE,
        );
        let mut moving = BOOL(0);
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut moving).cast()),
            Default::default(),
        );
        WAITING.with_borrow_mut(|w| {
            if let Some(waiting) = w {
                waiting.window = Some(window);
                waiting.since = moving.as_bool().then(Instant::now);
                let _ = KillTimer(None, waiting.timer);
                let pace = if moving.as_bool() { FRAME } else { FOLLOW };
                waiting.timer = SetTimer(None, 0, pace, Some(tick));
            }
        });
    }
}

/// The window with a title bar on this thread.
fn host() -> Option<HWND> {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the local below, which outlives the enumeration.
        unsafe {
            let caption = GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_CAPTION.0;
            if IsWindowVisible(window).as_bool() && caption == WS_CAPTION.0 {
                *(found.0 as *mut Option<HWND>) = Some(window);
                return false.into();
            }
        }
        true.into()
    }
    let mut found: Option<HWND> = None;
    // SAFETY: the callback runs before the call returns.
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(look),
            LPARAM(&raw mut found as isize),
        );
    }
    found
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint(window);
            LRESULT(0)
        }
        // SAFETY: the arguments are passed on unchanged.
        _ => unsafe { DefWindowProcW(window, message, wide, long) },
    }
}

fn mix(from: [f32; 3], to: [f32; 3], part: f32) -> [f32; 3] {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * part)
}

/// Colour of the text at `x`, from 0 at its left to 1 at its right. The colours
/// of the logo pass over it to the right, then its blue passes back to the left.
fn colour(x: f32, millis: f32, plain: [f32; 3]) -> [f32; 3] {
    let arrow = ARROW
        .windows(2)
        .find(|pair| x <= pair[1].0)
        .map_or(ARROW[2].1, |pair| {
            let ((start, from), (end, to)) = (pair[0], pair[1]);
            mix(from, to, (x - start) / (end - start))
        });
    let passed = |x: f32, millis: f32| {
        let time = (millis / PASS).clamp(0.0, 1.0);
        let front = time * time * (3.0 - 2.0 * time) * (1.0 + EDGE);
        ((front - x) / EDGE).clamp(0.0, 1.0)
    };
    let half = PASS + PAUSE;
    let round = millis % (2.0 * half);
    if round < half {
        let before = if millis < half { plain } else { BLUE };
        mix(before, arrow, passed(x, round))
    } else {
        mix(arrow, BLUE, passed(1.0 - x, round - half))
    }
}

fn bitmap(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Rows from top to bottom.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Draws the text once in white on black. The frames only colour it.
fn letters(text: &str, dpi: u32) -> Option<Letters> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return None;
    }
    // SAFETY: every object made here is released here, and the pixels are read
    // before their bitmap goes.
    unsafe {
        let canvas = CreateCompatibleDC(None);
        let font = CreateFontW(
            -((15 * dpi / 96) as i32),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let font_before = SelectObject(canvas, font.into());
        let mut area = RECT::default();
        DrawTextW(
            canvas,
            &mut wide,
            &mut area,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        let (width, height) = (area.right, area.bottom);
        let mut pixels = std::ptr::null_mut();
        let picture = CreateDIBSection(
            Some(canvas),
            &bitmap(width, height),
            DIB_RGB_COLORS,
            &mut pixels,
            None,
            0,
        );
        let mut found = None;
        if let Ok(picture) = picture {
            let picture_before = SelectObject(canvas, picture.into());
            SetBkMode(canvas, TRANSPARENT);
            SetTextColor(canvas, COLORREF(0xffffff));
            DrawTextW(canvas, &mut wide, &mut area, DT_SINGLELINE | DT_NOPREFIX);
            let _ = GdiFlush();
            let count = (width * height) as usize;
            let cover = std::slice::from_raw_parts(pixels as *const u32, count)
                .iter()
                .map(|pixel| *pixel as u8)
                .collect();
            found = Some(Letters {
                dpi,
                width,
                height,
                cover,
            });
            SelectObject(canvas, picture_before);
            let _ = DeleteObject(picture.into());
        }
        SelectObject(canvas, font_before);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(canvas);
        found
    }
}

/// The coloured text on the background, as 0x00RRGGBB.
fn frame(letters: &Letters, millis: Option<f32>, back: [f32; 3], plain: [f32; 3]) -> Vec<u32> {
    let columns: Vec<_> = (0..letters.width)
        .map(|x| {
            let x = (x as f32 + 0.5) / letters.width as f32;
            millis.map_or(plain, |millis| colour(x, millis, plain))
        })
        .collect();
    letters
        .cover
        .chunks_exact(letters.width as usize)
        .flat_map(|row| row.iter().zip(&columns))
        .map(|(cover, front)| {
            let [r, g, b] = mix(back, *front, f32::from(*cover) / 255.0).map(|c| c.round() as u32);
            r << 16 | g << 8 | b
        })
        .collect()
}

fn paint(window: HWND) {
    // SAFETY: the handle belongs to this thread.
    let dpi = unsafe { GetDpiForWindow(window) };
    let (back, picture) = WAITING.with_borrow_mut(|w| {
        let Some(waiting) = w else {
            return ([0.0; 3], None);
        };
        // --bg and --text-muted of the page.
        let (back, plain) = if waiting.dark {
            ([30.0; 3], [176.0; 3])
        } else {
            ([255.0; 3], [89.0; 3])
        };
        if waiting.letters.as_ref().is_none_or(|l| l.dpi != dpi) {
            waiting.letters = letters(&waiting.text, dpi);
        }
        let millis = waiting
            .since
            .map(|since| since.elapsed().as_millis() as f32);
        let picture = waiting
            .letters
            .as_ref()
            .map(|l| (l.width, l.height, frame(l, millis, back, plain)));
        (back, picture)
    });
    // SAFETY: every object made here is released here, and the pixels fill the
    // size given with them.
    unsafe {
        let mut area = RECT::default();
        let _ = GetClientRect(window, &mut area);
        let mut state = PAINTSTRUCT::default();
        let canvas = BeginPaint(window, &mut state);
        if let Some((width, height, pixels)) = picture {
            let (x, y) = ((area.right - width) / 2, (area.bottom - height) / 2);
            SetDIBitsToDevice(
                canvas,
                x,
                y,
                width as u32,
                height as u32,
                0,
                0,
                0,
                height as u32,
                pixels.as_ptr().cast(),
                &bitmap(width, height),
                DIB_RGB_COLORS,
            );
            // The background goes around the text, which would flicker below it.
            ExcludeClipRect(canvas, x, y, x + width, y + height);
        }
        let brush = CreateSolidBrush(COLORREF(back[0] as u32 * 0x010101));
        FillRect(canvas, &area, brush);
        let _ = DeleteObject(brush.into());
        let _ = EndPaint(window, &state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetWindowTextW, IsWindow, PeekMessageW, MSG, PM_REMOVE, SWP_NOMOVE,
        SWP_NOZORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW,
    };

    fn pump(time: u64) {
        let end = Instant::now() + Duration::from_millis(time);
        let mut message = MSG::default();
        while Instant::now() < end {
            // SAFETY: the message is a local.
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&message) };
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn child(host: HWND) -> Option<HWND> {
        unsafe { GetWindow(host, GW_CHILD) }.ok()
    }

    fn size(window: HWND) -> (i32, i32) {
        let mut area = RECT::default();
        unsafe { GetClientRect(window, &mut area) }.unwrap();
        (area.right, area.bottom)
    }

    #[test]
    fn covers_a_slow_start_and_stays_out_of_a_fast_one() {
        // SAFETY: a plain window of a system class, off the screen and never activated.
        let make = |parent: Option<HWND>| unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("Static"),
                w!(""),
                if parent.is_some() {
                    WS_CHILD | WS_VISIBLE
                } else {
                    WS_OVERLAPPEDWINDOW
                },
                -4000,
                -4000,
                400,
                300,
                parent,
                None,
                None,
                None,
            )
            .unwrap()
        };
        let host = make(None);
        unsafe {
            use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
            let _ = ShowWindow(host, SW_SHOWNOACTIVATE);
        }

        start("Hazırlanıyor…".into(), true, Duration::from_millis(400));
        pump(60);
        finish();
        pump(500);
        assert_eq!(child(host), None, "a fast start shows no text");

        start("Hazırlanıyor…".into(), true, Duration::from_millis(50));
        pump(300);
        let text = child(host).expect("a slow start shows the text");
        let mut name = [0; 64];
        let length = unsafe { GetWindowTextW(text, &mut name) } as usize;
        assert_eq!(String::from_utf16_lossy(&name[..length]), "Hazırlanıyor…");
        assert_eq!(size(text), size(host));

        // The browser window arrives in front, and the user resizes.
        let browser = make(Some(host));
        unsafe { SetWindowPos(browser, Some(HWND_TOP), 0, 0, 400, 300, SWP_NOACTIVATE) }.unwrap();
        let keep = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER;
        unsafe { SetWindowPos(host, None, 0, 0, 640, 480, keep) }.unwrap();
        pump(400);
        assert_eq!(child(host), Some(text));
        assert_eq!(size(text), size(host));

        finish();
        assert!(!unsafe { IsWindow(Some(text)) }.as_bool());
        assert_eq!(child(host), Some(browser));
        finish();
        unsafe { DestroyWindow(host) }.unwrap();
    }

    #[test]
    fn colours_pass_to_the_right_and_blue_comes_back() {
        const GREY: [f32; 3] = [176.0; 3];
        let half = PASS + PAUSE;
        for x in [0.0, 0.5, 1.0] {
            assert_eq!(colour(x, 0.0, GREY), GREY);
            // The next round starts from blue, without a jump.
            assert_eq!(colour(x, 2.0 * half - 1.0, GREY), BLUE);
            assert_eq!(colour(x, 2.0 * half, GREY), BLUE);
        }
        // Halfway there, the left has the colour of the logo and the right waits.
        assert_eq!(colour(0.0, PASS / 2.0, GREY), ARROW[0].1);
        assert_eq!(colour(1.0, PASS / 2.0, GREY), GREY);
        assert_eq!(colour(0.0, half - 1.0, GREY), ARROW[0].1);
        assert_eq!(colour(1.0, half - 1.0, GREY), ARROW[2].1);
        // Halfway back, the right is blue and the left waits.
        assert_eq!(colour(1.0, half + PASS / 2.0, GREY), BLUE);
        assert_eq!(colour(0.0, half + PASS / 2.0, GREY), ARROW[0].1);
    }

    #[test]
    fn draws_the_text_at_every_scale() {
        let small = letters("Hazırlanıyor…", 96).unwrap();
        let large = letters("Hazırlanıyor…", 192).unwrap();
        assert!(large.width > small.width && large.height > small.height);
        assert!(small.cover.iter().any(|c| *c > 200));
        let still = frame(&small, None, [30.0; 3], [176.0; 3]);
        assert_eq!(still.len(), (small.width * small.height) as usize);
        assert!(still
            .iter()
            .all(|p| (0x1e1e1e..=0xb0b0b0).contains(p) && p & 0xff == p >> 16));
        let moving = frame(&small, Some(PASS), [30.0; 3], [176.0; 3]);
        assert!(moving.iter().any(|p| p & 0xff > (p >> 16) + 60));
        assert!(letters("", 96).is_none());
    }

    #[test]
    fn follows_the_chosen_theme() {
        assert!(dark(Theme::Dark));
        assert!(!dark(Theme::Light));
    }
}
