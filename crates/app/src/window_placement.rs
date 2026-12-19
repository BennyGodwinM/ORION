//! TOR-01-vMMxqON: the main window's size, position, and maximized state, read from and restored
//! to the real window through Windows' own placement API (`GetWindowPlacement` /
//! `SetWindowPlacement`).
//!
//! Windows keeps the *normal* (un-maximized) rectangle separately from the maximized state, even
//! while the window is maximized. Reading that pair, instead of inferring it from per-frame
//! window rectangles, has no race: a frame that reports the maximized rectangle before the
//! maximized flag, or the default creation rectangle before a restore takes effect, can never be
//! mistaken for the normal geometry.
//!
//! A window minimized from the maximized state is recorded as maximized (Windows'
//! `WPF_RESTORETOMAXIMIZED`), so it comes back maximized.
//!
//! Mixed DPI (issue #65): the rectangle is in physical pixels, as Windows stores placements, so
//! the DPI the window had when it was saved is recorded with it. Restored onto a display with a
//! different scale factor (another monitor, or the same monitor's scaling changed), the size is
//! converted to that display's DPI — the window opens at the same size *as the user sees it* —
//! keeping its top-left corner, then clamped onto the display. If moving the window onto that
//! display makes it rescale itself (WM_DPICHANGED), the intended rectangle is put back.

use serde::{Deserialize, Serialize};

/// The DPI Windows calls 100% scale.
pub const BASE_DPI: u32 = 96;

/// The window's placement as Windows reports it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// The normal (restored) outer rectangle — left, top, right, bottom — in physical pixels,
    /// in Windows workspace coordinates (what `GetWindowPlacement` returns and
    /// `SetWindowPlacement` takes).
    pub normal: [i32; 4],
    pub maximized: bool,
    /// The window's DPI when the placement was read (96 = 100% scale). 0 = unknown (state saved
    /// before issue #65): restored without conversion.
    #[serde(default)]
    pub dpi: u32,
}

/// Converts `rect`'s size from `from_dpi` to `to_dpi`, keeping its top-left corner — the same
/// size as the user sees it on a display with another scale factor. Unknown (0) or equal DPIs
/// leave it unchanged.
pub fn scale_for_dpi(rect: [i32; 4], from_dpi: u32, to_dpi: u32) -> [i32; 4] {
    if from_dpi == 0 || to_dpi == 0 || from_dpi == to_dpi {
        return rect;
    }
    let scale = |len: i32| (len as f64 * to_dpi as f64 / from_dpi as f64).round() as i32;
    let width = scale(rect[2] - rect[0]);
    let height = scale(rect[3] - rect[1]);
    [rect[0], rect[1], rect[0] + width, rect[1] + height]
}

/// Moves `rect` (left, top, right, bottom) so it lies inside `area`, shrinking it only when it
/// is larger than `area` — the "clamped to a visible display" half of TOR-01-vMMxqON. A rectangle
/// already inside `area` is returned unchanged.
pub fn clamp_into(rect: [i32; 4], area: [i32; 4]) -> [i32; 4] {
    let width = (rect[2] - rect[0]).min(area[2] - area[0]);
    let height = (rect[3] - rect[1]).min(area[3] - area[1]);
    let left = rect[0].clamp(area[0], area[2] - width);
    let top = rect[1].clamp(area[1], area[3] - height);
    [left, top, left + width, top + height]
}

/// Reads the window's current placement. `None` if Windows refuses (not a window) or off
/// Windows.
pub fn read(hwnd: isize) -> Option<Placement> {
    #[cfg(windows)]
    {
        win32::read(hwnd)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        None
    }
}

/// Whether a window ended up where `apply` put it: the intended normal rectangle and show
/// state, and — when maximized — a real window rectangle (`window_rect`, screen coordinates)
/// that covers the work area of its display (`work_area`) yet lies within `max_bounds`, the
/// display's full rectangle grown by the window frame (a maximized window's frame hangs just
/// off the display). A DPI change while the window moves onto another display can leave any of
/// these stale — a maximized window sized for the old display's scale is too small or too large.
pub fn settled(
    intended_normal: [i32; 4],
    maximized: bool,
    actual: Placement,
    window_rect: [i32; 4],
    work_area: [i32; 4],
    max_bounds: [i32; 4],
) -> bool {
    let covers = window_rect[0] <= work_area[0]
        && window_rect[1] <= work_area[1]
        && window_rect[2] >= work_area[2]
        && window_rect[3] >= work_area[3];
    let within = window_rect[0] >= max_bounds[0]
        && window_rect[1] >= max_bounds[1]
        && window_rect[2] <= max_bounds[2]
        && window_rect[3] <= max_bounds[3];
    actual.normal == intended_normal
        && actual.maximized == maximized
        && (!maximized || (covers && within))
}

/// The outer (frame, caption and menu bar included) size, in the window's own current physical
/// pixels, of `hwnd` with a client area of `min_client` logical units — what the window must be
/// at least to show that client area. (0, 0) off Windows.
pub fn min_outer_size_now(hwnd: isize, min_client: (f32, f32)) -> (i32, i32) {
    #[cfg(windows)]
    {
        win32::min_outer_size_now(hwnd, min_client)
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, min_client);
        (0, 0)
    }
}

/// Grows `rect` (keeping its top-left corner) so it is at least `min_size` (width, height).
pub fn grow_to(rect: [i32; 4], min_size: (i32, i32)) -> [i32; 4] {
    let width = (rect[2] - rect[0]).max(min_size.0);
    let height = (rect[3] - rect[1]).max(min_size.1);
    [rect[0], rect[1], rect[0] + width, rect[1] + height]
}

/// Restores `placement` onto the window — its size converted to the DPI of the display nearest
/// to it, grown to the window's minimum client size `min_client` (logical units, as given to
/// `ViewportBuilder::with_min_inner_size`; Windows does not enforce a window's minimum on a
/// programmatic placement), then clamped onto that display's work area. A rectangle remembered
/// from a display that is gone, rearranged, or rescaled thus opens fully visible at the same
/// apparent size, never below the layout floor. Returns `false` if Windows refused.
///
/// Floor vs. visibility: on a display whose work area is smaller than the minimum window (below
/// about 1024 x 768 plus frame — e.g. a small remote-desktop session), staying fully visible
/// wins: the clamp shrinks the window to the work area, under the floor. The user can still see
/// and reach every edge; the alternative, a window larger than the display, cannot be.
pub fn apply(hwnd: isize, placement: Placement, min_client: (f32, f32)) -> bool {
    #[cfg(windows)]
    {
        win32::apply(hwnd, placement, min_client)
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, placement, min_client);
        false
    }
}

#[cfg(windows)]
mod win32 {
    use super::{clamp_into, grow_to, scale_for_dpi, settled, Placement, BASE_DPI};

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct WindowPlacement {
        length: u32,
        flags: u32,
        show_cmd: u32,
        min_position: Point,
        max_position: Point,
        normal_position: Rect,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MonitorInfo {
        size: u32,
        monitor: Rect,
        work: Rect,
        flags: u32,
    }

    const SW_SHOWNORMAL: u32 = 1;
    const SW_SHOWNOACTIVATE: u32 = 4;
    const SW_SHOWMINIMIZED: u32 = 2;
    const SW_SHOWMAXIMIZED: u32 = 3;
    const SW_MINIMIZE: u32 = 6;
    const SW_SHOWMINNOACTIVE: u32 = 7;
    const WPF_RESTORETOMAXIMIZED: u32 = 0x0002;
    const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowPlacement(hwnd: isize, placement: *mut WindowPlacement) -> i32;
        fn SetWindowPlacement(hwnd: isize, placement: *const WindowPlacement) -> i32;
        fn MonitorFromRect(rect: *const Rect, flags: u32) -> isize;
        fn MonitorFromPoint(point: Point, flags: u32) -> isize;
        fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
        fn GetDpiForWindow(hwnd: isize) -> u32;
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn GetMenu(hwnd: isize) -> isize;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
        fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
        fn AdjustWindowRectExForDpi(
            rect: *mut Rect,
            style: u32,
            menu: i32,
            ex_style: u32,
            dpi: u32,
        ) -> i32;
    }

    /// `min_outer_size` at the window's own current DPI (100% if Windows does not report it).
    pub(super) fn min_outer_size_now(hwnd: isize, min_client: (f32, f32)) -> (i32, i32) {
        // SAFETY: plain value argument; 0 for an invalid window.
        let dpi = match unsafe { GetDpiForWindow(hwnd) } {
            0 => BASE_DPI,
            dpi => dpi,
        };
        min_outer_size(hwnd, min_client, dpi)
    }

    /// The outer size, in `dpi` pixels, of `hwnd` with a client area of `min_client` logical
    /// units — its own frame, caption and menu bar included. (0, 0) if no minimum is set. If
    /// Windows cannot compute the frame, the client size alone is used (a warning is logged) —
    /// a floor slightly too small rather than none.
    fn min_outer_size(hwnd: isize, min_client: (f32, f32), dpi: u32) -> (i32, i32) {
        if min_client.0 <= 0.0 && min_client.1 <= 0.0 {
            return (0, 0);
        }
        const GWL_STYLE: i32 = -16;
        const GWL_EXSTYLE: i32 = -20;
        let scale = dpi as f32 / BASE_DPI as f32;
        let client = (
            (min_client.0 * scale).ceil() as i32,
            (min_client.1 * scale).ceil() as i32,
        );
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: client.0,
            bottom: client.1,
        };
        // SAFETY: plain value arguments and a valid `rect` that outlives the call.
        let adjusted = unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let has_menu = (GetMenu(hwnd) != 0) as i32;
            AdjustWindowRectExForDpi(&mut rect, style, has_menu, ex_style, dpi)
        };
        if adjusted == 0 {
            tracing::warn!(
                "could not measure the window frame; the restored window may be slightly \
                 below its minimum size"
            );
            return client;
        }
        (rect.right - rect.left, rect.bottom - rect.top)
    }

    #[link(name = "shcore")]
    extern "system" {
        fn GetDpiForMonitor(monitor: isize, kind: i32, dpi_x: *mut u32, dpi_y: *mut u32) -> i32;
    }

    /// `monitor`'s effective DPI (its scale factor), or 0 if Windows does not report it.
    fn monitor_dpi(monitor: isize) -> u32 {
        const MDT_EFFECTIVE_DPI: i32 = 0;
        let (mut x, mut y) = (0u32, 0u32);
        // SAFETY: both out-pointers are valid for the call.
        if monitor == 0
            || unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) } != 0
        {
            return 0;
        }
        x
    }

    /// The work area (screen coordinates) of `monitor`, if Windows reports it.
    fn work_area(monitor: isize) -> Option<[i32; 4]> {
        monitor_rects(monitor).map(|(_, work)| work)
    }

    /// `monitor`'s full rectangle and its work area (screen coordinates).
    fn monitor_rects(monitor: isize) -> Option<([i32; 4], [i32; 4])> {
        let mut info = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is valid for the call and `info.size` is set as required.
        if monitor == 0 || unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return None;
        }
        Some((to_array(info.monitor), to_array(info.work)))
    }

    /// How far a maximized window's frame may hang off the display at `dpi`: the sizing frame
    /// plus the padded border, horizontally and vertically.
    fn maximized_frame(dpi: u32) -> (i32, i32) {
        const SM_CXSIZEFRAME: i32 = 32;
        const SM_CYSIZEFRAME: i32 = 33;
        const SM_CXPADDEDBORDER: i32 = 92;
        // SAFETY: plain value arguments.
        unsafe {
            let padded = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            (
                GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + padded,
                GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + padded,
            )
        }
    }

    fn to_array(r: Rect) -> [i32; 4] {
        [r.left, r.top, r.right, r.bottom]
    }

    fn from_array(a: [i32; 4]) -> Rect {
        Rect {
            left: a[0],
            top: a[1],
            right: a[2],
            bottom: a[3],
        }
    }

    pub(super) fn read(hwnd: isize) -> Option<Placement> {
        let mut wp = WindowPlacement {
            length: std::mem::size_of::<WindowPlacement>() as u32,
            ..Default::default()
        };
        // SAFETY: `wp` is a correctly sized, initialized WINDOWPLACEMENT that outlives the call.
        if unsafe { GetWindowPlacement(hwnd, &mut wp) } == 0 {
            return None;
        }
        Some(Placement {
            normal: to_array(wp.normal_position),
            maximized: wp.show_cmd == SW_SHOWMAXIMIZED
                || (matches!(
                    wp.show_cmd,
                    SW_SHOWMINIMIZED | SW_MINIMIZE | SW_SHOWMINNOACTIVE
                ) && wp.flags & WPF_RESTORETOMAXIMIZED != 0),
            // SAFETY: plain value argument; 0 for an invalid window.
            dpi: unsafe { GetDpiForWindow(hwnd) },
        })
    }

    /// Workspace coordinates are screen coordinates offset by the primary display's work-area
    /// origin; monitor work areas are in screen coordinates.
    fn workspace_origin() -> (i32, i32) {
        // SAFETY: plain value arguments; no pointers.
        let primary = unsafe { MonitorFromPoint(Point { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        work_area(primary).map_or((0, 0), |w| (w[0], w[1]))
    }

    /// The work area of the display nearest `placement_rect` (given in placement coordinates),
    /// returned in placement coordinates — where `apply` must clamp that rectangle to.
    #[cfg(test)]
    pub(super) fn nearest_work_area(placement_rect: [i32; 4]) -> [i32; 4] {
        let (ox, oy) = workspace_origin();
        let r = placement_rect;
        let rect = from_array([r[0] + ox, r[1] + oy, r[2] + ox, r[3] + oy]);
        // SAFETY: `rect` is valid for the call.
        let nearest = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
        let w = work_area(nearest).expect("a display");
        [w[0] - ox, w[1] - oy, w[2] - ox, w[3] - oy]
    }

    /// The primary display's work area, in screen coordinates.
    #[cfg(test)]
    pub(super) fn primary_work_area() -> [i32; 4] {
        // SAFETY: plain value arguments; no pointers.
        let primary = unsafe { MonitorFromPoint(Point { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        work_area(primary).expect("a primary display")
    }

    pub(super) fn apply(hwnd: isize, placement: Placement, min_client: (f32, f32)) -> bool {
        let (ox, oy) = workspace_origin();
        let n = placement.normal;
        let screen = [n[0] + ox, n[1] + oy, n[2] + ox, n[3] + oy];
        let rect = from_array(screen);
        // SAFETY: `rect` is valid for the call.
        let nearest = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
        // Issue #65: the same apparent size on a display with another scale factor...
        let target_dpi = match monitor_dpi(nearest) {
            // SAFETY: plain value argument.
            0 => unsafe { GetDpiForWindow(hwnd) },
            dpi => dpi,
        };
        let scaled = scale_for_dpi(screen, placement.dpi, target_dpi);
        // ... never below the window's minimum size — Windows does not enforce it on a
        // programmatic placement, and converting to a lower scale can fall under it ...
        let floored = grow_to(scaled, min_outer_size(hwnd, min_client, target_dpi));
        // ... and fully on the display.
        let c = work_area(nearest).map_or(floored, |work| clamp_into(floored, work));
        let wp = WindowPlacement {
            length: std::mem::size_of::<WindowPlacement>() as u32,
            flags: 0,
            show_cmd: if placement.maximized {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWNORMAL
            },
            min_position: Point { x: -1, y: -1 },
            max_position: Point { x: -1, y: -1 },
            normal_position: from_array([c[0] - ox, c[1] - oy, c[2] - ox, c[3] - oy]),
        };
        // SAFETY: `wp` is a correctly sized, initialized WINDOWPLACEMENT that outlives the call.
        if unsafe { SetWindowPlacement(hwnd, &wp) } == 0 {
            return false;
        }
        // Moving onto a display with another DPI makes the window rescale itself
        // (WM_DPICHANGED) after the size was already converted — its normal rectangle, show
        // state, or (maximized) real rectangle can be left stale; put it back. Now on that
        // display, it does not rescale again.
        if !is_settled(hwnd, to_array(wp.normal_position), placement.maximized) {
            if placement.maximized {
                // Windows ignores a maximize request for a window it already considers
                // maximized, stale rectangle and all — so first take it out of the maximized
                // state (to the normal rectangle, without activating it), then maximize afresh.
                let unmaximize = WindowPlacement {
                    show_cmd: SW_SHOWNOACTIVATE,
                    ..wp
                };
                // SAFETY: as above.
                unsafe { SetWindowPlacement(hwnd, &unmaximize) };
            }
            // SAFETY: as above.
            return unsafe { SetWindowPlacement(hwnd, &wp) != 0 };
        }
        true
    }

    /// `settled`, measured on the real window and the display it is now on.
    pub(super) fn is_settled(hwnd: isize, intended_normal: [i32; 4], maximized: bool) -> bool {
        let Some(actual) = read(hwnd) else {
            return false;
        };
        let mut window = Rect::default();
        // SAFETY: `window` outlives the call; plain value arguments.
        let (got_rect, monitor) = unsafe {
            (
                GetWindowRect(hwnd, &mut window) != 0,
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
            )
        };
        let Some((full, work)) = monitor_rects(monitor) else {
            return false;
        };
        // SAFETY: plain value argument.
        let dpi = match unsafe { GetDpiForWindow(hwnd) } {
            0 => BASE_DPI,
            dpi => dpi,
        };
        let (fx, fy) = maximized_frame(dpi);
        let max_bounds = [full[0] - fx, full[1] - fy, full[2] + fx, full[3] + fy];
        got_rect
            && settled(
                intended_normal,
                maximized,
                actual,
                to_array(window),
                work,
                max_bounds,
            )
    }

    /// `monitor_dpi` of the display nearest `placement_rect` (placement coordinates).
    #[cfg(test)]
    pub(super) fn nearest_dpi(placement_rect: [i32; 4]) -> u32 {
        let (ox, oy) = workspace_origin();
        let r = placement_rect;
        let rect = from_array([r[0] + ox, r[1] + oy, r[2] + ox, r[3] + oy]);
        // SAFETY: `rect` is valid for the call.
        monitor_dpi(unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) })
    }
}

/// Test-only: a rectangle well inside the primary display's work area — half its size, offset by
/// an eighth — as `(screen coordinates, placement coordinates)`. Real-window tests use it so they
/// hold on any display size (CI runners have small displays, where a fixed large rectangle would
/// rightly be clamped).
#[cfg(all(test, windows))]
pub(crate) fn test_rect() -> ([i32; 4], [i32; 4]) {
    let a = win32::primary_work_area();
    let (w, h) = (a[2] - a[0], a[3] - a[1]);
    let placement = [w / 8, h / 8, w / 8 + w / 2, h / 8 + h / 2];
    let screen = [
        a[0] + placement[0],
        a[1] + placement[1],
        a[0] + placement[2],
        a[1] + placement[3],
    ];
    (screen, placement)
}

/// Test-only: the primary display's whole work area, as `(screen coordinates, placement
/// coordinates)` — a window rectangle that restores exactly on any display even with the app's
/// minimum size applied: where the minimum fits, the work area is at least that large; where it
/// does not (a small CI desktop), the minimum is clamped back to exactly this work area.
#[cfg(all(test, windows))]
pub(crate) fn test_rect_full() -> ([i32; 4], [i32; 4]) {
    let a = win32::primary_work_area();
    (a, [0, 0, a[2] - a[0], a[3] - a[1]])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-01-vMMxqON: a rectangle off the display is pulled fully onto it; one already on it is
    /// untouched; one larger than the display is shrunk to fit.
    #[test]
    fn test_clamp_into_visible_area() {
        let area = [0, 0, 1920, 1040];
        assert_eq!(clamp_into([100, 100, 900, 700], area), [100, 100, 900, 700]);
        assert_eq!(
            clamp_into([-500, 5000, 300, 5600], area),
            [0, 440, 800, 1040]
        );
        assert_eq!(
            clamp_into([3000, 10, 3800, 610], area),
            [1120, 10, 1920, 610]
        );
        assert_eq!(clamp_into([-10, -10, 4000, 3000], area), area);
    }

    /// TOR-01-vMMxqON, against a real Win32 window: a maximized placement round-trips with its
    /// normal rectangle intact, un-maximizing returns exactly to that rectangle, and a placement
    /// remembered far off every display is restored onto one.
    #[cfg(windows)]
    #[test]
    fn test_placement_round_trips_on_a_real_window() {
        let window = test_window::TestWindow::new();
        let hwnd = window.hwnd;
        let (_, inside) = test_rect();
        let (width, height) = (inside[2] - inside[0], inside[3] - inside[1]);

        let wanted = Placement {
            normal: inside,
            maximized: true,
            dpi: 0,
        };
        assert!(apply(hwnd, wanted, NO_MINIMUM));
        let read_back = read(hwnd).expect("placement");
        assert!(read_back.maximized);
        assert_eq!(
            read_back.normal, wanted.normal,
            "normal rect kept while maximized"
        );
        window.restore();
        let after = read(hwnd).expect("placement");
        assert!(!after.maximized);
        assert_eq!(after.normal, wanted.normal, "un-maximizing returns to it");

        let off_screen = Placement {
            normal: [-40000, -40000, -40000 + width, -40000 + height],
            maximized: false,
            dpi: 0,
        };
        assert!(apply(hwnd, off_screen, NO_MINIMUM));
        let pulled = read(hwnd).expect("placement");
        let area = win32::nearest_work_area(off_screen.normal);
        assert!(
            pulled.normal[0] >= area[0]
                && pulled.normal[1] >= area[1]
                && pulled.normal[2] <= area[2]
                && pulled.normal[3] <= area[3],
            "{pulled:?} lies inside the work area {area:?}"
        );
        assert_eq!(
            pulled.normal,
            clamp_into(off_screen.normal, area),
            "moved exactly onto the nearest display's work area"
        );
        assert_eq!(pulled.normal[2] - pulled.normal[0], width, "size kept");
        assert_eq!(pulled.normal[3] - pulled.normal[1], height, "size kept");
    }

    /// TOR-01-vMMxqON: a rectangle larger than the display (as on a small CI desktop) is shrunk
    /// onto the nearest display's work area — checked against the real work area, so it holds on
    /// any display size.
    #[cfg(windows)]
    #[test]
    fn test_oversized_placement_fits_the_real_work_area() {
        let window = test_window::TestWindow::new();
        let huge = Placement {
            normal: [-100, -100, 20000, 15000],
            maximized: false,
            dpi: 0,
        };
        assert!(apply(window.hwnd, huge, NO_MINIMUM));
        let fitted = read(window.hwnd).expect("placement");
        let area = win32::nearest_work_area(huge.normal);
        assert_eq!(fitted.normal, clamp_into(huge.normal, area), "{area:?}");
    }

    /// Issue #65: the size converts between scale factors, keeping the top-left corner; unknown
    /// or equal DPIs leave the rectangle alone.
    #[test]
    fn test_scale_for_dpi() {
        let r = [100, 50, 1100, 850]; // 1000 x 800
        assert_eq!(
            scale_for_dpi(r, 192, 96),
            [100, 50, 600, 450],
            "200% -> 100%"
        );
        assert_eq!(
            scale_for_dpi(r, 96, 192),
            [100, 50, 2100, 1650],
            "100% -> 200%"
        );
        assert_eq!(
            scale_for_dpi(r, 96, 144),
            [100, 50, 1600, 1250],
            "100% -> 150%"
        );
        assert_eq!(scale_for_dpi(r, 120, 120), r);
        assert_eq!(scale_for_dpi(r, 0, 96), r, "unknown source DPI");
        assert_eq!(scale_for_dpi(r, 96, 0), r, "unknown target DPI");
    }

    /// State saved before issue #65 has no `dpi`: it still loads, as unknown (no conversion).
    #[test]
    fn test_placement_without_dpi_still_loads() {
        let old: Placement =
            serde_json::from_str(r#"{"normal":[1,2,3,4],"maximized":true}"#).unwrap();
        assert_eq!(old.dpi, 0);
        assert_eq!(old.normal, [1, 2, 3, 4]);
    }

    /// Issue #65, against a real window: the placement records the window's DPI, and one saved
    /// on a display at twice this display's scale (e.g. 200% vs 100%) is restored here at the
    /// same apparent size — half the pixels — with its top-left corner kept. Saved at this
    /// display's own DPI, it restores pixel-exact.
    #[cfg(windows)]
    #[test]
    fn test_placement_saved_at_another_scale_restores_at_the_same_apparent_size() {
        let window = test_window::TestWindow::new();
        let (_, inside) = test_rect();
        let here = win32::nearest_dpi(inside);
        assert!(here >= BASE_DPI, "this display's DPI: {here}");

        let same_scale = Placement {
            normal: inside,
            maximized: false,
            dpi: here,
        };
        assert!(apply(window.hwnd, same_scale, NO_MINIMUM));
        let read_back = read(window.hwnd).expect("placement");
        assert_eq!(read_back.normal, inside, "same scale: pixel-exact");
        assert_eq!(read_back.dpi, here, "the window's DPI is recorded");

        let saved_at_double = Placement {
            normal: inside,
            maximized: false,
            dpi: here * 2,
        };
        assert!(apply(window.hwnd, saved_at_double, NO_MINIMUM));
        let restored = read(window.hwnd).expect("placement");
        assert_eq!(restored.normal, scale_for_dpi(inside, here * 2, here));
        assert_eq!(
            restored.normal[2] - restored.normal[0],
            ((inside[2] - inside[0]) as f64 / 2.0).round() as i32,
            "half the pixels: the same apparent size"
        );
        assert_eq!(
            (restored.normal[0], restored.normal[1]),
            (inside[0], inside[1]),
            "top-left corner kept"
        );
    }

    /// No minimum window size — tests of placement alone.
    #[cfg(windows)]
    const NO_MINIMUM: (f32, f32) = (0.0, 0.0);

    /// Issue #65 / UX Baseline "Layout floor": converting to a lower scale can shrink the
    /// rectangle below the window's minimum size, and Windows does not enforce a window's
    /// minimum on a programmatic placement. On a real window, a placement that would end up a
    /// quarter of its size is restored no smaller than the minimum client area (converted to this
    /// display's pixels) — maximized or not.
    #[cfg(windows)]
    #[test]
    fn test_restore_never_goes_below_the_minimum_client_size() {
        #[repr(C)]
        #[derive(Default)]
        struct ClientRect {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }
        #[link(name = "user32")]
        extern "system" {
            fn GetClientRect(hwnd: isize, rect: *mut ClientRect) -> i32;
        }
        let min_client = (700.0_f32, 500.0_f32);
        for maximized in [false, true] {
            let window = test_window::TestWindow::new();
            let (_, inside) = test_rect();
            let here = win32::nearest_dpi(inside);
            // Saved at four times this scale: converted, it would be a quarter of the size.
            let tiny_after_scaling = Placement {
                normal: [inside[0], inside[1], inside[0] + 1200, inside[1] + 900],
                maximized,
                dpi: here * 4,
            };
            assert!(apply(window.hwnd, tiny_after_scaling, min_client));
            let p = read(window.hwnd).expect("placement");
            assert_eq!(p.maximized, maximized);
            window.restore();
            let mut client = ClientRect::default();
            // SAFETY: live window owned by this test; `client` outlives the call.
            unsafe { GetClientRect(window.hwnd, &mut client) };
            let scale = here as f32 / BASE_DPI as f32;
            let (min_w, min_h) = (
                (min_client.0 * scale).ceil() as i32,
                (min_client.1 * scale).ceil() as i32,
            );
            assert!(
                client.right - client.left >= min_w && client.bottom - client.top >= min_h,
                "maximized={maximized}: client {}x{} is below the {min_w} x {min_h} minimum",
                client.right - client.left,
                client.bottom - client.top
            );
        }
    }

    /// Issue #65 review: `settled` catches every way a DPI change can leave the window stale —
    /// the normal rectangle, the show state, and, when maximized, a real rectangle that no
    /// longer covers the display's work area.
    #[test]
    fn test_settled_detects_stale_window_state() {
        let normal = [100, 100, 900, 700];
        let work = [0, 0, 1920, 1040];
        // The display is 1920 x 1080; the frame hangs off it by up to 8 px.
        let bounds = [-8, -8, 1928, 1088];
        let maximized_rect = [-8, -8, 1928, 1048];
        let actual = |maximized| Placement {
            normal,
            maximized,
            dpi: 96,
        };
        let check = |intended_max, placement, rect| {
            settled(normal, intended_max, placement, rect, work, bounds)
        };
        assert!(check(true, actual(true), maximized_rect));
        assert!(
            !check(true, actual(true), [0, 0, 960, 520]),
            "maximized but too small (sized for a lower scale or smaller display)"
        );
        assert!(
            !check(true, actual(true), [-16, -16, 3856, 2096]),
            "maximized but too large (sized for a higher scale or larger display)"
        );
        assert!(
            !check(true, actual(false), maximized_rect),
            "show state lost"
        );
        let moved = Placement {
            normal: [0, 0, 800, 600],
            ..actual(false)
        };
        assert!(
            !check(false, moved, [0, 0, 800, 600]),
            "normal rect rescaled"
        );
        assert!(
            check(false, actual(false), normal),
            "a normal window's real rectangle is its normal rectangle"
        );
    }

    /// Issue #65 review, on a real window: a maximized window whose real rectangle has gone
    /// stale (as after a DPI change) is detected as unsettled, and `apply` puts it right.
    #[cfg(windows)]
    #[test]
    fn test_stale_maximized_window_is_detected_and_corrected() {
        let window = test_window::TestWindow::new();
        let (screen, inside) = test_rect();
        let wanted = Placement {
            normal: inside,
            maximized: true,
            dpi: 0,
        };
        assert!(apply(window.hwnd, wanted, NO_MINIMUM));
        assert!(win32::is_settled(window.hwnd, inside, true));

        // The maximized window's real rectangle shrinks (what a stale DPI rescale leaves).
        window.set_rect([screen[0], screen[1], screen[0] + 300, screen[1] + 200]);
        assert!(
            !win32::is_settled(window.hwnd, inside, true),
            "a stale maximized rectangle is noticed"
        );

        assert!(apply(window.hwnd, wanted, NO_MINIMUM));
        assert!(
            win32::is_settled(window.hwnd, inside, true),
            "apply restores it: maximized over the work area, normal rectangle intact"
        );
    }

    /// Issue #65 review: the other way round — a maximized window that has gone stale *too
    /// large* (as when sized for a higher scale or a larger display) is detected and corrected.
    #[cfg(windows)]
    #[test]
    fn test_oversized_maximized_window_is_detected_and_corrected() {
        let window = test_window::TestWindow::new();
        let (_, inside) = test_rect();
        let wanted = Placement {
            normal: inside,
            maximized: true,
            dpi: 0,
        };
        assert!(apply(window.hwnd, wanted, NO_MINIMUM));
        assert!(win32::is_settled(window.hwnd, inside, true));

        // Twice the display in each direction, well past its frame.
        let a = win32::primary_work_area();
        let (w, h) = (a[2] - a[0], a[3] - a[1]);
        window.set_rect([a[0] - w / 2, a[1] - h / 2, a[2] + w / 2, a[3] + h / 2]);
        assert!(
            !win32::is_settled(window.hwnd, inside, true),
            "an oversized maximized rectangle is noticed"
        );

        assert!(apply(window.hwnd, wanted, NO_MINIMUM));
        assert!(
            win32::is_settled(window.hwnd, inside, true),
            "apply restores it: maximized within the display, normal rectangle intact"
        );
    }

    /// Issue #65 review: the floor counts the window's real native menu bar. A real window with a
    /// real HMENU, restored from a placement that would end up tiny, has at least the minimum
    /// client area — and is taller than the same restore without a menu bar, by that bar.
    #[cfg(windows)]
    #[test]
    fn test_floor_counts_the_native_menu_bar() {
        #[repr(C)]
        #[derive(Default)]
        struct R {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }
        #[link(name = "user32")]
        extern "system" {
            fn CreateMenu() -> isize;
            fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
            fn SetMenu(hwnd: isize, menu: isize) -> i32;
            fn GetMenu(hwnd: isize) -> isize;
            fn DrawMenuBar(hwnd: isize) -> i32;
            fn GetClientRect(hwnd: isize, rect: *mut R) -> i32;
            fn GetWindowRect(hwnd: isize, rect: *mut R) -> i32;
        }
        const MF_STRING: u32 = 0;
        let min_client = (700.0_f32, 500.0_f32);
        let restore = |with_menu: bool| {
            let window = test_window::TestWindow::new();
            if with_menu {
                let label: Vec<u16> = "File\0".encode_utf16().collect();
                // SAFETY: live window owned by this test; `label` outlives the call; the menu
                // is destroyed with the window.
                unsafe {
                    let menu = CreateMenu();
                    assert_ne!(menu, 0);
                    AppendMenuW(menu, MF_STRING, 1, label.as_ptr());
                    assert_ne!(SetMenu(window.hwnd, menu), 0);
                    DrawMenuBar(window.hwnd);
                    assert_ne!(GetMenu(window.hwnd), 0);
                }
            }
            let (_, inside) = test_rect();
            let tiny = Placement {
                normal: [inside[0], inside[1], inside[0] + 40, inside[1] + 30],
                maximized: false,
                dpi: 0,
            };
            assert!(apply(window.hwnd, tiny, min_client));
            let (mut client, mut outer) = (R::default(), R::default());
            // SAFETY: live window; both rects outlive the calls.
            unsafe {
                GetClientRect(window.hwnd, &mut client);
                GetWindowRect(window.hwnd, &mut outer);
            }
            (
                (client.right - client.left, client.bottom - client.top),
                outer.bottom - outer.top,
            )
        };
        let here = win32::nearest_dpi(test_rect().1);
        let scale = here as f32 / BASE_DPI as f32;
        let min = (
            (min_client.0 * scale).ceil() as i32,
            (min_client.1 * scale).ceil() as i32,
        );
        let (client_with_menu, outer_with_menu) = restore(true);
        let (_, outer_without_menu) = restore(false);
        assert!(
            client_with_menu.0 >= min.0 && client_with_menu.1 >= min.1,
            "with a menu bar the client area {client_with_menu:?} still meets {min:?}"
        );
        assert!(
            outer_with_menu > outer_without_menu,
            "the menu bar was added to the floor ({outer_with_menu} vs {outer_without_menu})"
        );
    }

    /// The floor only grows a rectangle that is too small, from its top-left corner.
    #[test]
    fn test_grow_to() {
        assert_eq!(grow_to([10, 20, 110, 70], (300, 200)), [10, 20, 310, 220]);
        assert_eq!(grow_to([10, 20, 510, 420], (300, 200)), [10, 20, 510, 420]);
        assert_eq!(grow_to([10, 20, 110, 420], (300, 200)), [10, 20, 310, 420]);
    }

    /// A window minimized from maximized is recorded as maximized (WPF_RESTORETOMAXIMIZED) —
    /// relaunched, it comes back maximized; one minimized from normal comes back normal.
    #[cfg(windows)]
    #[test]
    fn test_minimized_from_maximized_is_recorded_maximized() {
        let (screen, inside) = test_rect();
        let window = test_window::TestWindow::new();
        window.set_rect(screen);
        window.maximize();
        window.minimize();
        let p = read(window.hwnd).expect("placement");
        assert!(p.maximized, "{p:?}");
        assert_eq!(p.normal, inside);

        let normal = test_window::TestWindow::new();
        normal.set_rect(screen);
        normal.restore();
        normal.minimize();
        assert!(!read(normal.hwnd).expect("placement").maximized);
    }
}

/// A real, plain top-level Win32 window (built-in STATIC class) for tests that drive the
/// placement code — and the app's own window-state code — against the real OS. Destroyed on
/// drop.
#[cfg(all(test, windows))]
pub(crate) mod test_window {
    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowExW(
            ex_style: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: isize,
            menu: isize,
            instance: isize,
            param: *mut std::os::raw::c_void,
        ) -> isize;
        fn DestroyWindow(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, w: i32, h: i32, f: u32) -> i32;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
        fn PeekMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn SetLayeredWindowAttributes(hwnd: isize, key: u32, alpha: u8, flags: u32) -> i32;
    }

    #[repr(C)]
    #[derive(Default)]
    struct Msg {
        hwnd: isize,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
        private: u32,
    }

    const PM_REMOVE: u32 = 0x0001;

    const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
    /// Layered (made fully transparent below), no taskbar button, never activated by a click —
    /// so test windows never flash on screen.
    const WS_EX_INVISIBLE_TEST: u32 = 0x0008_0000 | 0x0000_0080 | 0x0800_0000;
    const LWA_ALPHA: u32 = 0x0000_0002;
    const SW_HIDE: i32 = 0;
    const SW_MINIMIZE: i32 = 6;
    const SW_SHOWMAXIMIZED: i32 = 3;
    const SW_RESTORE: i32 = 9;
    const SWP_NOZORDER_NOACTIVATE: u32 = 0x0004 | 0x0010;

    /// Issue #65: test windows are per-monitor DPI aware, as the app's own window is (winit
    /// makes the app process so), so their placement and DPI are reported in real pixels.
    fn per_monitor_dpi_aware_thread() {
        const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
        #[link(name = "user32")]
        extern "system" {
            fn SetThreadDpiAwarenessContext(context: isize) -> isize;
        }
        // SAFETY: plain value argument; affects only windows this thread creates afterwards.
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    }

    pub(crate) struct TestWindow {
        pub(crate) hwnd: isize,
    }

    impl TestWindow {
        /// A hidden, fully transparent window at (100, 100), 640 x 480.
        pub(crate) fn new() -> Self {
            per_monitor_dpi_aware_thread();
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let title: Vec<u16> = "ORION placement test\0".encode_utf16().collect();
            // SAFETY: both strings are NUL-terminated and outlive the call.
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_INVISIBLE_TEST,
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_OVERLAPPEDWINDOW,
                    100,
                    100,
                    640,
                    480,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                )
            };
            assert_ne!(hwnd, 0, "could not create a test window");
            // SAFETY: `hwnd` is the live layered window just created.
            unsafe { SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA) };
            Self { hwnd }
        }

        /// Minimizes the window, as the title bar's Minimize button does (SC_MINIMIZE →
        /// SW_MINIMIZE: the window is deactivated and the next one activated — unlike
        /// SW_SHOWMINIMIZED, which would leave the minimized window active).
        pub(crate) fn minimize(&self) {
            // SAFETY: `hwnd` is a live window owned by this test.
            unsafe { ShowWindow(self.hwnd, SW_MINIMIZE) };
        }

        /// Moves and resizes the window, as a user dragging its frame does.
        pub(crate) fn set_rect(&self, rect: [i32; 4]) {
            // SAFETY: `hwnd` is a live window owned by this test.
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    0,
                    rect[0],
                    rect[1],
                    rect[2] - rect[0],
                    rect[3] - rect[1],
                    SWP_NOZORDER_NOACTIVATE,
                )
            };
        }

        /// Maximizes the window, as the title bar's Maximize button does.
        pub(crate) fn maximize(&self) {
            // SAFETY: `hwnd` is a live window owned by this test.
            unsafe { ShowWindow(self.hwnd, SW_SHOWMAXIMIZED) };
        }

        /// Un-maximizes the window, as the title bar's Restore button does.
        pub(crate) fn restore(&self) {
            // SAFETY: `hwnd` is a live window owned by this test.
            unsafe { ShowWindow(self.hwnd, SW_RESTORE) };
        }

        /// Runs this thread's message loop until no message is waiting — what a real window's
        /// event loop does with posted messages such as WM_CLOSE.
        pub(crate) fn pump_messages(&self) {
            let mut msg = Msg::default();
            // SAFETY: `msg` outlives every call; messages are dispatched to this thread's windows.
            unsafe {
                while PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }

        /// `false` once the window has been destroyed (e.g. closed by WM_CLOSE).
        pub(crate) fn is_open(&self) -> bool {
            // SAFETY: plain value argument.
            unsafe { IsWindow(self.hwnd) != 0 }
        }

        /// The window's current outer rectangle in screen coordinates.
        pub(crate) fn rect(&self) -> [i32; 4] {
            let mut r = Rect::default();
            // SAFETY: `r` outlives the call; `hwnd` is a live window owned by this test.
            unsafe { GetWindowRect(self.hwnd, &mut r) };
            [r.left, r.top, r.right, r.bottom]
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: `hwnd` is a live window owned by this test.
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
                DestroyWindow(self.hwnd);
            }
        }
    }
}
