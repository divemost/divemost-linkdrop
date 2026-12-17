// SPDX-License-Identifier: GPL-3.0-or-later
//! Native hit testing keeps Windows move, snap, system menu and edge resizing
//! while Iced paints a single title row matching the selected theme.
use iced::window::{self, raw_window_handle::RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{
            DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE,
            DWMWCP_DONOTROUND, DWMWCP_ROUND,
        },
        Gdi::{
            GetMonitorInfoW, MonitorFromWindow, ScreenToClient, MONITORINFO,
            MONITOR_DEFAULTTONEAREST,
        },
    },
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::EnableWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

pub const HEIGHT: f32 = 44.;
pub const BUTTON_WIDTH: f32 = 46.;

fn handle(window: &dyn window::Window) -> Option<HWND> {
    let RawWindowHandle::Win32(raw) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    Some(raw.hwnd.get() as HWND)
}

unsafe fn corners(hwnd: HWND) {
    // Older DWM versions safely ignore unsupported attributes.
    let preference = if IsZoomed(hwnd) != 0 {
        DWMWCP_DONOTROUND
    } else {
        DWMWCP_ROUND
    };
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        (&raw const preference).cast(),
        4,
    );
}

unsafe fn monitor(hwnd: HWND) -> Option<MONITORINFO> {
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    (GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) != 0)
        .then_some(info)
}

fn maximize_limits(monitor: RECT, work: RECT) -> (POINT, POINT) {
    (
        POINT {
            x: work.left - monitor.left,
            y: work.top - monitor.top,
        },
        POINT {
            x: work.right - work.left,
            y: work.bottom - work.top,
        },
    )
}

fn attach(window: &dyn window::Window, owner: Option<isize>) -> Option<isize> {
    let hwnd = handle(window)?;
    // SAFETY: Iced invokes this on the owner thread with a live HWND.
    // The small icon belongs to winit for the lifetime of this window.
    unsafe {
        let icon = SendMessageW(hwnd, WM_GETICON, ICON_SMALL as usize, 0);
        if icon != 0 {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon);
        }
        let no_border = 0xffff_fffe_u32; // DWMWA_COLOR_NONE
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&raw const no_border).cast(),
            4,
        );
        corners(hwnd);
        if let Some(owner) = owner {
            let parent = owner as HWND;
            if IsWindow(parent) == 0
                || SetWindowSubclass(hwnd, Some(dialog_proc), 2, owner as usize) == 0
            {
                return None;
            }
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner);
            if let Some(info) = monitor(parent) {
                let area = info.rcWork;
                let mut rect = area;
                GetWindowRect(parent, &mut rect);
                let scale = GetDpiForWindow(parent) as f32 / 96.;
                let inset = (12. * scale) as i32;
                let w = ((752. * scale) as i32)
                    .min(area.right - area.left - 2 * inset)
                    .max(1);
                let h = ((720. * scale) as i32)
                    .min(area.bottom - area.top - 2 * inset)
                    .max(1);
                let x = ((rect.left + rect.right - w) / 2)
                    .min(area.right - inset - w)
                    .max(area.left + inset);
                let y = ((rect.top + rect.bottom - h) / 2)
                    .min(area.bottom - inset - h)
                    .max(area.top + inset);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            EnableWindow(parent, 0);
        } else if SetWindowSubclass(hwnd, Some(frame_proc), 1, 0) == 0 {
            return None;
        }
    }
    Some(hwnd as isize)
}

// This dialog and its owner are created on the same Iced UI thread.
unsafe extern "system" fn dialog_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    owner: usize,
) -> LRESULT {
    if msg == WM_DESTROY {
        EnableWindow(owner as HWND, 1);
    }
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(dialog_proc), id);
    }
    DefSubclassProc(hwnd, msg, w, l)
}

fn hit_test(x: f32, y: f32, width: f32, height: f32, maximized: bool) -> u32 {
    if !maximized {
        let left = x < 5.;
        let right = x >= width - 5.;
        if y < 5. {
            return if left {
                HTTOPLEFT
            } else if right {
                HTTOPRIGHT
            } else {
                HTTOP
            };
        }
        if y >= height - 5. {
            return if left {
                HTBOTTOMLEFT
            } else if right {
                HTBOTTOMRIGHT
            } else {
                HTBOTTOM
            };
        }
        if left {
            return HTLEFT;
        }
        if right {
            return HTRIGHT;
        }
    }
    if y < HEIGHT && x < width - 4. * BUTTON_WIDTH {
        HTCAPTION
    } else {
        HTCLIENT
    }
}

// SAFETY: installed only by attach, with no borrowed data across callbacks.
// Forward all unrelated messages and detach before the HWND is destroyed.
unsafe extern "system" fn frame_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(frame_proc), id);
    } else if msg == WM_GETMINMAXINFO {
        // Preserve winit's tracking limits and constrain the outer window too.
        let result = DefSubclassProc(hwnd, msg, w, l);
        if let Some(info) = monitor(hwnd) {
            let bounds = &mut *(l as *mut MINMAXINFO);
            (bounds.ptMaxPosition, bounds.ptMaxSize) = maximize_limits(info.rcMonitor, info.rcWork);
        }
        return result;
    } else if msg == WM_SIZE && w != SIZE_MINIMIZED as usize {
        corners(hwnd);
    } else if msg == WM_NCHITTEST {
        // Screen coordinates can be negative on a secondary display.
        let mut point = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        let mut bounds = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if ScreenToClient(hwnd, &mut point) != 0 && GetClientRect(hwnd, &mut bounds) != 0 {
            let scale = GetDpiForWindow(hwnd) as f32 / 96.;
            if scale > 0. {
                return hit_test(
                    point.x as f32 / scale,
                    point.y as f32 / scale,
                    bounds.right as f32 / scale,
                    bounds.bottom as f32 / scale,
                    IsZoomed(hwnd) != 0,
                ) as LRESULT;
            }
        }
    }
    DefSubclassProc(hwnd, msg, w, l)
}

use super::{rgb, App, Message, Page};
use iced::widget::{button, container, image, row, space, text};
use iced::{Element, Font, Task};

#[derive(Debug, Clone)]
pub enum Action {
    Opened(window::Id),
    Attached(window::Id, Option<isize>),
    DialogAttached,
    Minimize(window::Id),
    ToggleMaximize(window::Id),
    Maximized(bool),
}

#[derive(Default)]
pub struct Frame {
    pub id: Option<window::Id>,
    pub native_fallback: bool,
    maximized: bool,
    owner: Option<isize>,
}

impl Frame {
    pub fn attach_dialog(&self, id: window::Id) -> Task<Action> {
        let Some(parent) = self.owner else {
            return Task::none();
        };
        window::run(id, move |w| attach(w, Some(parent))).map(|_| Action::DialogAttached)
    }
    pub fn update(&mut self, action: Action) -> Task<Action> {
        match action {
            Action::Opened(id) => {
                window::run(id, |w| attach(w, None)).map(move |ok| Action::Attached(id, ok))
            }
            // Restore the standard title bar if the OS could not install our hit testing.
            Action::Attached(id, None) => {
                self.native_fallback = true;
                window::toggle_decorations(id)
            }
            Action::DialogAttached => Task::none(),
            Action::Attached(id, Some(owner)) => {
                self.owner = Some(owner);
                self.id = Some(id);
                window::is_maximized(id).map(Action::Maximized)
            }
            Action::Minimize(id) => window::minimize(id, true),
            Action::ToggleMaximize(id) => window::toggle_maximize(id),
            Action::Maximized(value) => {
                self.maximized = value;
                Task::none()
            }
        }
    }
}

fn control(glyph: &'static str, size: u32, action: Message) -> Element<'static, Message> {
    let close = matches!(action, Message::CloseRequested(_));
    let icon = text(glyph)
        .size(size)
        .font(Font::with_name("Segoe MDL2 Assets"))
        .shaping(text::Shaping::Advanced);
    button(container(icon).center_x(BUTTON_WIDTH).center_y(HEIGHT))
        .padding(0)
        .style(move |theme: &iced::Theme, state| {
            let hover = matches!(state, button::Status::Hovered | button::Status::Pressed);
            let mut style = button::Style {
                text_color: theme.palette().text,
                ..Default::default()
            };
            if hover && close {
                style.background = Some(rgb(0xc42b1c).into());
                style.text_color = iced::Color::WHITE;
            } else if hover {
                style.background = Some(style.text_color.scale_alpha(0.10).into());
            }
            style
        })
        .on_press(action)
        .into()
}

impl App {
    pub(super) fn title_bar(&self, id: window::Id) -> Element<'_, Message> {
        let settings = if !self.downloading() {
            control("\u{e713}", 17, Message::ShowSettings(Page::Preferences))
        } else {
            space::horizontal().width(BUTTON_WIDTH).into()
        };
        row![
            space::horizontal().width(14),
            image(self.logo.clone()).width(28).height(28),
            space::horizontal().width(9),
            text("Linkdrop").size(17),
            space::horizontal(),
            settings,
            control("\u{e921}", 11, Message::Frame(Action::Minimize(id))),
            control(
                if self.frame.maximized {
                    "\u{e923}"
                } else {
                    "\u{e922}"
                },
                11,
                Message::Frame(Action::ToggleMaximize(id))
            ),
            control("\u{e8bb}", 11, Message::CloseRequested(id)),
        ]
        .height(HEIGHT)
        .align_y(iced::Alignment::Center)
        .into()
    }
}

#[test]
fn title_bar_reserves_controls_and_resize_edges() {
    assert_eq!(hit_test(40., 20., 840., 540., false), HTCAPTION);
    assert_eq!(hit_test(660., 20., 840., 540., false), HTCLIENT);
    assert_eq!(hit_test(839., 1., 840., 540., false), HTTOPRIGHT);
    assert_eq!(hit_test(839., 1., 840., 540., true), HTCLIENT);
    assert_eq!(hit_test(1., 539., 840., 540., false), HTBOTTOMLEFT);
    assert_eq!(hit_test(20., HEIGHT, 840., 540., false), HTCLIENT);
}

#[test]
fn maximize_reserves_taskbar_on_secondary_monitor() {
    let (pos, size) = maximize_limits(
        RECT {
            left: -1600,
            top: 0,
            right: 0,
            bottom: 900,
        },
        RECT {
            left: -1552,
            top: 0,
            right: 0,
            bottom: 900,
        },
    );
    assert_eq!((pos.x, pos.y, size.x, size.y), (48, 0, 1552, 900));
    let (pos, size) = maximize_limits(
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        },
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        },
    );
    assert_eq!((pos.x, pos.y, size.x, size.y), (0, 0, 1920, 1032));
}
