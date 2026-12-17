// SPDX-License-Identifier: GPL-3.0-or-later
//! Native hit testing keeps Windows move, snap, system menu and edge resizing
//! while Iced paints a single title row matching the selected theme.
use iced::window::{self, raw_window_handle::RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

pub const HEIGHT: f32 = 44.;
pub const BUTTON_WIDTH: f32 = 46.;

fn attach(window: &dyn window::Window) -> bool {
    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return false;
    };
    let hwnd = handle.hwnd.get() as HWND;
    // SAFETY: Iced invokes this on the owner thread with a live HWND.
    // The small icon belongs to winit for the lifetime of this window.
    unsafe {
        let icon = SendMessageW(hwnd, WM_GETICON, ICON_SMALL as usize, 0);
        if icon != 0 {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon);
        }
        SetWindowSubclass(hwnd, Some(frame_proc), 1, 0) != 0
    }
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
    Attached(window::Id, bool),
    Minimize(window::Id),
    ToggleMaximize(window::Id),
    Maximized(bool),
}

#[derive(Default)]
pub struct Frame {
    pub id: Option<window::Id>,
    maximized: bool,
}

impl Frame {
    pub fn update(&mut self, action: Action) -> Task<Action> {
        match action {
            Action::Opened(id) => window::run(id, attach).map(move |ok| Action::Attached(id, ok)),
            // Restore the standard title bar if the OS could not install our hit testing.
            Action::Attached(id, false) => window::toggle_decorations(id),
            Action::Attached(id, true) => {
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
        let main = self.page == Page::Main;
        let settings = if main && !self.downloading() {
            control("\u{e713}", 17, Message::ShowSettings(Page::Preferences))
        } else {
            space::horizontal().width(BUTTON_WIDTH).into()
        };
        row![
            space::horizontal().width(14),
            image(self.logo.clone()).width(28).height(28),
            space::horizontal().width(9),
            text(if main {
                "Linkdrop"
            } else {
                "Linkdrop   /   Settings"
            })
            .size(17),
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
