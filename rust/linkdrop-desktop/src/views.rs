// SPDX-License-Identifier: GPL-3.0-or-later
//! Presentation only: render the current application state and emit messages.

use super::{rgb, App, Message, Page, CONTENT};
use iced::alignment::Horizontal;
use iced::widget::{
    button, checkbox, column, container, image, pick_list, progress_bar, row, scrollable, space,
    text, text_input, Column,
};
use iced::{Border, Color, Element, Length, Theme};
use linkdrop_core::{
    dependencies::{self, Install},
    engine::Purpose,
};
use std::collections::VecDeque;

const GEAR_DARK: &[u8] = include_bytes!("../assets/gear-dark.png");
const GEAR_LIGHT: &[u8] = include_bytes!("../assets/gear-light.png");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const THEME: &[&str] = &["System", "Light", "Dark"];
const SIGNIN: &[&str] = &[
    "No sign-in fallback",
    "Use an exported cookie file",
    "Use my browser",
];
const CLIENTS: &[&str] = &[
    "Automatic",
    "Android VR",
    "Embedded web",
    "Mobile web",
    "Web",
    "TV",
    "iOS",
    "Android",
];
const VC: &[&str] = &["Automatic", "H.264 / AVC (widely compatible)", "VP9", "AV1"];
const AC: &[&str] = &["Automatic", "AAC", "Opus"];

/// Logo screen geometry, in logical pixels: the approved logo at a modest
/// size, the gap to the loading bar below it, and the bar itself.
const SPLASH_LOGO: f32 = 96.;
const SPLASH_GAP: f32 = 28.;
const BAR_TRACK: f32 = 160.;
const BAR_SEGMENT: f32 = BAR_TRACK * 0.3;
const BAR_HEIGHT: f32 = 4.;
/// One slide of the loading-bar segment across the track, in seconds.
const BAR_PASS: f32 = 1.2;

fn options(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn selector<'a>(
    items: &[&str],
    selected: &str,
    on_select: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    pick_list(options(items), Some(selected.to_owned()), on_select)
        .width(Length::Fill)
        .text_size(14)
        .padding([7, 10])
        .style(picker_style)
        .into()
}

// Use the original surfaces rather than Iced's default green-tinted dropdowns.
fn picker_style(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let dark = dark_theme(theme);
    let (surface, ink, muted, outline, accent) = if dark {
        (0x20282b, 0xebf2f1, 0xbecdcd, 0x667b7c, 0x60d8c5)
    } else {
        (0xffffff, 0x19292b, 0x455759, 0x849997, 0x00645b)
    };
    pick_list::Style {
        text_color: rgb(ink),
        placeholder_color: rgb(muted),
        handle_color: rgb(ink),
        background: rgb(surface).into(),
        border: Border {
            radius: 5.0.into(),
            width: 1.0,
            color: rgb(if status == pick_list::Status::Active {
                outline
            } else {
                accent
            }),
        },
    }
}

// Match the original WinForms UiTheme and RoundedButton states.
fn dark_theme(theme: &Theme) -> bool {
    theme.palette().background == rgb(0x161c1e)
}

fn button_style(theme: &Theme, status: button::Status, primary: bool) -> button::Style {
    use button::Status::{Active, Disabled, Hovered, Pressed};
    let dark = dark_theme(theme);
    let [surface, ink, outline, hover, track, disabled, disabled_ink] = if dark {
        [
            0x20282b, 0xebf2f1, 0x667b7c, 0x2f4142, 0x354244, 0x1e2628, 0x9caeaf,
        ]
    } else {
        [
            0xffffff, 0x19292b, 0x849997, 0xe3f1ed, 0xdae7e4, 0xe8efed, 0x546567,
        ]
    };
    let accent = if dark { 0x60d8c5 } else { 0x00645b };
    let primary_ink = if dark { 0x0d2824 } else { 0xffffff };
    let (fill, foreground, border) = match status {
        Disabled => (disabled, disabled_ink, outline),
        Active | Hovered | Pressed if primary => {
            let (hover_fill, pressed_fill) = if dark {
                (0x7ee8d7, 0x46c2ae)
            } else {
                (0x00544c, 0x004c45)
            };
            let fill = match status {
                Hovered => hover_fill,
                Pressed => pressed_fill,
                _ => accent,
            };
            (fill, primary_ink, fill)
        }
        Hovered => (hover, ink, outline),
        Pressed => (track, ink, outline),
        Active => (surface, ink, outline),
    };
    button::Style {
        background: Some(rgb(fill).into()),
        text_color: rgb(foreground),
        border: Border {
            color: rgb(border),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

fn action<'a>(label: &str, message: Option<Message>, primary: bool) -> Element<'a, Message> {
    let control = button(
        text(label.to_owned())
            .size(15)
            .width(Length::Fill)
            .align_x(Horizontal::Center),
    )
    .width(Length::Fill)
    .padding([9, 10])
    .style(move |theme, status| button_style(theme, status, primary));
    match message {
        Some(message) => control.on_press(message).into(),
        None => control.into(),
    }
}

fn section_action<'a>(
    label: &str,
    message: Message,
    selected: bool,
    width: f32,
) -> Element<'a, Message> {
    let control = button(
        text(label.to_owned())
            .size(15)
            .width(Length::Fill)
            .align_x(Horizontal::Center),
    )
    .width(Length::Fill)
    .padding([9, 8])
    .on_press(message)
    .style(move |theme: &Theme, status| {
        let dark = dark_theme(theme);
        let (surface, hover, track) = if dark {
            (0x161c1e, 0x2f4142, 0x354244)
        } else {
            (0xf6f9f8, 0xe3f1ed, 0xdae7e4)
        };
        let fill = match status {
            button::Status::Hovered => hover,
            button::Status::Pressed => track,
            _ => surface,
        };
        let ink = if selected {
            if dark {
                0xebf2f1
            } else {
                0x19292b
            }
        } else if dark {
            0xbecdcd
        } else {
            0x455759
        };
        button::Style {
            background: Some(rgb(fill).into()),
            text_color: rgb(ink),
            ..button::Style::default()
        }
    });
    let indicator = container(space::horizontal())
        .width(Length::Fill)
        .height(2)
        .style(move |theme: &Theme| {
            let dark = dark_theme(theme);
            let fill = if selected {
                if dark {
                    0x70decd
                } else {
                    0x00645b
                }
            } else if dark {
                0x354244
            } else {
                0xdae7e4
            };
            container::Style {
                background: Some(rgb(fill).into()),
                ..container::Style::default()
            }
        });
    column![control, indicator].width(width).into()
}

fn settings_action<'a>(
    label: &str,
    message: Option<Message>,
    primary: bool,
    width: f32,
) -> Element<'a, Message> {
    let control = button(
        text(label.to_owned())
            .size(14)
            .width(Length::Fill)
            .align_x(Horizontal::Center),
    )
    .width(width)
    .padding([7, 8])
    .style(move |theme, status| button_style(theme, status, primary));
    control.on_press_maybe(message).into()
}

fn scroll_style(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let dark = dark_theme(theme);
    let rail = &mut style.vertical_rail;
    rail.background = Some(rgb(if dark { 0x293537 } else { 0xe0e9e7 }).into());
    rail.border.radius = 4.0.into();
    rail.scroller.border.radius = 4.0.into();
    rail.scroller.background = rgb(match status {
        scrollable::Status::Dragged { .. } => {
            if dark {
                0x60d8c5
            } else {
                0x00645b
            }
        }
        _ => {
            if dark {
                0x708587
            } else {
                0x798f91
            }
        }
    })
    .into();
    style
}

fn fixed_action<'a>(
    label: &str,
    message: Option<Message>,
    primary: bool,
    width: f32,
) -> Element<'a, Message> {
    container(action(label, message, primary))
        .width(width)
        .into()
}

fn setting_row<'a>(
    title: &str,
    description: &str,
    control: Element<'a, Message>,
    muted: Color,
) -> Element<'a, Message> {
    row![
        column![
            text(title.to_owned()).size(15),
            text(description.to_owned()).size(13).color(muted)
        ]
        .spacing(4)
        .width(Length::Fill),
        container(control).width(300).align_x(Horizontal::Right)
    ]
    .spacing(24)
    .align_y(iced::Alignment::Center)
    .padding([5, 0])
    .into()
}

fn field<'a>(label: &str, control: Element<'a, Message>) -> Element<'a, Message> {
    column![text(label.to_owned()).size(13), control]
        .spacing(5)
        .width(Length::Fill)
        .into()
}

const LOG_LINE_HEIGHT: f32 = 20.0;

/// Keep the same log appearance for downloads and dependency operations.
fn log_panel(log: &VecDeque<String>, height: f32) -> Element<'_, Message> {
    let lines = log
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    let content = if lines.is_empty() {
        text("No activity yet.").size(14)
    } else {
        text(lines)
            .size(14)
            .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(
                LOG_LINE_HEIGHT,
            )))
            .wrapping(text::Wrapping::WordOrGlyph)
    };
    container(
        scrollable(content.width(Length::Fill))
            .width(Length::Fill)
            .height((height / LOG_LINE_HEIGHT).floor() * LOG_LINE_HEIGHT)
            .spacing(8)
            .style(scroll_style)
            .anchor_bottom(),
    )
    .width(Length::Fill)
    .padding(10)
    .style(|theme: &Theme| {
        let dark = dark_theme(theme);
        container::Style {
            background: Some(rgb(if dark { 0x20282b } else { 0xffffff }).into()),
            text_color: Some(rgb(if dark { 0xebf2f1 } else { 0x19292b })),
            border: Border {
                color: rgb(if dark { 0x354244 } else { 0xdae7e4 }),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..container::Style::default()
        }
    })
    .into()
}

/// Left edge of the loading-bar segment `elapsed` seconds after startup.
/// The segment slides from one end of the track to the other and back with
/// a smooth ease that fully stops at each end; a segment as wide as the
/// track (or wider) stays put.
fn bar_offset(elapsed: f32, track: f32, segment: f32) -> f32 {
    if segment >= track {
        return 0.;
    }
    let span = track - segment;
    let eased = 0.5 - 0.5 * (std::f32::consts::PI * elapsed / BAR_PASS).cos();
    (eased * span).clamp(0., span)
}

/// Flat, fully rounded quads for the loading bar: the track in the theme's
/// track colour and the moving segment in its primary colour.
fn bar_style(dark: bool, segment: bool) -> container::Style {
    let colour = match (segment, dark) {
        (true, true) => 0x60d8c5,
        (true, false) => 0x00645b,
        (false, true) => 0x354244,
        (false, false) => 0xdae7e4,
    };
    container::Style {
        background: Some(rgb(colour).into()),
        border: Border {
            radius: (BAR_HEIGHT / 2.).into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

impl App {
    pub(super) fn view(&self, id: iced::window::Id) -> Element<'_, Message> {
        if Some(id) == self.dialog {
            return container(self.settings_page())
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: 10.,
                    right: 6.,
                    bottom: 20.,
                    left: 32.,
                })
                .into();
        }
        // Before the fonts are ready the main window shows only the logo
        // screen, which covers the whole window including the row that
        // would draw the wordmark: no words anywhere, or the first layout
        // would block on the same parse the background thread is running.
        if !self.fonts_ready {
            return self.logo_screen();
        }
        let cap = (880.0 + (self.window_size.width - 1920.0).max(0.0) * 0.2).min(1120.0);
        let body = scrollable(
            container(
                container(self.main_page())
                    .padding([
                        if self.compact_details() || self.integrated_title() {
                            14
                        } else {
                            22
                        },
                        26,
                    ])
                    .width(Length::Fill)
                    .max_width(cap),
            )
            .center_x(Length::Fill),
        )
        .style(scroll_style)
        .width(Length::Fill)
        .height(Length::Fill);
        #[cfg(windows)]
        if self.integrated_title() {
            return column![self.title_bar(self.main_id), body]
                .height(Length::Fill)
                .into();
        }
        body.into()
    }

    /// The first window while the fonts load: the approved logo and an
    /// indeterminate loading bar, nothing else. It must never lay out a
    /// word, or its first frame would block on the font parse. Close
    /// requests still arrive through the close-requests subscription.
    fn logo_screen(&self) -> Element<'_, Message> {
        let elapsed = self
            .frame_at
            .checked_duration_since(self.startup)
            .unwrap_or_default()
            .as_secs_f32();
        let dark = self.dark();
        let segment = container(space::horizontal())
            .width(BAR_SEGMENT)
            .height(BAR_HEIGHT)
            .style(move |_: &Theme| bar_style(dark, true));
        let bar = container(row![
            space::horizontal().width(bar_offset(elapsed, BAR_TRACK, BAR_SEGMENT)),
            segment,
        ])
        .width(BAR_TRACK)
        .height(BAR_HEIGHT)
        .clip(true)
        .style(move |_: &Theme| bar_style(dark, false));
        container(
            column![
                image(self.logo.clone())
                    .width(SPLASH_LOGO)
                    .height(SPLASH_LOGO),
                bar,
            ]
            .spacing(SPLASH_GAP)
            .align_x(Horizontal::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|theme: &Theme| container::Style {
            background: Some(theme.palette().background.into()),
            ..container::Style::default()
        })
        .into()
    }

    fn integrated_title(&self) -> bool {
        #[cfg(windows)]
        {
            !self.frame.native_fallback
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    fn compact_details(&self) -> bool {
        self.details && self.window_size.height < 670.
    }

    fn brand_row(&self) -> Element<'_, Message> {
        let icon = image(image::Handle::from_bytes(if self.dark() {
            GEAR_DARK
        } else {
            GEAR_LIGHT
        }))
        .width(18)
        .height(18);
        let gear_btn = button(icon).padding(9).style(button::text);
        let gear_btn = if self.downloading() {
            gear_btn
        } else {
            gear_btn.on_press(Message::ShowSettings(Page::Preferences))
        };
        row![
            image(self.logo.clone()).width(46).height(46),
            text("Linkdrop").size(30),
            space::horizontal(),
            gear_btn
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center)
        .into()
    }
    fn main_page(&self) -> Element<'_, Message> {
        let busy = self.downloading();
        let ready = self.can_start();
        let mut url = text_input("Paste video links", &self.links).padding(8);
        let mut folder = text_input("Select a folder", &self.folder).padding(8);
        if !busy {
            url = url.on_input(Message::Links);
            if ready {
                url = url.on_submit(Message::Start)
            }
            folder = folder.on_input(Message::Folder)
        }
        // A disabled selection occupies the same space as the live picker.
        let selection = |options, value: &String, change: fn(String) -> Message| {
            if busy {
                text_input("", value).size(14).padding(7).into()
            } else {
                selector(options, value, change)
            }
        };
        let fields = row![
            field(
                "Content",
                selection(CONTENT, &self.content, Message::Content)
            ),
            field(
                "Format",
                selection(self.formats(), &self.format, Message::Format)
            ),
            field(
                if self.content == "Audio only" {
                    "Encoding quality"
                } else {
                    "Maximum resolution"
                },
                selection(self.qualities(), &self.quality, Message::Quality)
            )
        ]
        .spacing(12);
        let compact = self.compact_details();
        let mut layout = column![
            (!self.integrated_title()).then(|| self.brand_row()),
            (!compact).then(|| text(
                "Save video or audio from supported websites. YouTube sign-in is optional."
            )
            .size(13)
            .color(self.muted())),
            text("Video links (separate with commas)").size(15),
            row![
                url,
                fixed_action("Paste", (!busy).then_some(Message::Paste), false, 86.)
            ]
            .spacing(10),
            (!compact).then(|| text("Download settings").size(15)),
            fields,
            text("Save to").size(15),
            row![
                folder,
                fixed_action("Browse…", (!busy).then_some(Message::Browse), false, 106.)
            ]
            .spacing(10),
            button(
                row![
                    image(
                        self.chevrons[usize::from(self.dark()) * 2 + usize::from(self.details)]
                            .clone()
                    )
                    .width(16)
                    .height(16),
                    text("Download details").size(14)
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center)
            )
            .on_press(Message::ToggleDetails)
            .style(button::text)
            .padding([6, 0])
        ]
        .spacing(if compact { 6 } else { 10 });
        if self.details {
            // Keep the result and action row visible at the default size.
            let reserved = if compact { 435.0 } else { 550.0 };
            let height = (self.window_size.height - reserved).max(44.0);
            layout = layout.push(log_panel(&self.log, height));
        }
        let progress = progress_bar(0.0..=100.0, self.progress).girth(8);
        let status = row![
            text(&self.status).size(15).width(Length::Fill),
            (self.available_updates().next().is_some() && !self.busy()).then(|| button(
                text("Updates available").size(14)
            )
            .style(button::text)
            .padding(0)
            .on_press(Message::ShowSettings(Page::Dependencies))),
            (!self.ready() && !self.checking_required() && !self.updating()).then(|| button(
                text("Manage dependencies…").size(14)
            )
            .padding(0)
            .style(button::text)
            .on_press(Message::ShowSettings(Page::Dependencies))),
            self.new_release
                .as_ref()
                .filter(|_| self.settings.check_updates && !self.busy())
                .map(|release| button(
                    text(format!("Linkdrop {} available", release.version)).size(14)
                )
                .style(button::text)
                .padding(0)
                .on_press(Message::OpenNewRelease))
        ]
        .spacing(16)
        .align_y(iced::Alignment::Center);
        layout = layout.push(status).push(
            row![
                progress,
                fixed_action("Cancel", busy.then_some(Message::Cancel), false, 98.),
                fixed_action("Download", ready.then_some(Message::Start), true, 140.)
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center),
        );
        if !self.detail.is_empty() {
            layout = layout.push(text(&self.detail).size(13).color(self.muted()));
        }
        layout.into()
    }
    fn diagnostic(&self, purpose: Purpose) -> Element<'_, Message> {
        let problem = self.diagnostic_problem(purpose);
        let (placeholder, label, hint) = if purpose == Purpose::TestSignIn {
            (
                "Direct YouTube video link",
                "Save & test access",
                "Checks access with your saved sign-in without downloading the video.",
            )
        } else {
            (
                "Video link",
                "Save & list formats",
                "Lists formats anonymously without downloading the video.",
            )
        };
        column![
            text(problem.unwrap_or(hint)).size(13).color(self.muted()),
            row![
                text_input(placeholder, &self.check_link)
                    .on_input(Message::CheckLink)
                    .size(14)
                    .padding(7),
                settings_action(
                    label,
                    problem.is_none().then_some(Message::Diagnostic(purpose)),
                    false,
                    185.
                )
            ]
            .spacing(10)
        ]
        .spacing(6)
        .into()
    }

    fn settings_page(&self) -> Element<'_, Message> {
        let tab = |label, page, width| {
            section_action(label, Message::ShowSettings(page), self.page == page, width)
        };
        let tabs = row![
            tab("Preferences", Page::Preferences, 130.),
            tab("Dependencies", Page::Dependencies, 148.),
            tab("About", Page::About, 92.),
            iced::widget::mouse_area(space::horizontal().height(40))
                .on_press(Message::DragSettings),
            button(
                text("×")
                    .size(23)
                    .width(Length::Fill)
                    .align_x(Horizontal::Center)
            )
            .width(42)
            .padding(5)
            .style(button::text)
            .on_press_maybe((!self.updating()).then_some(Message::Back))
        ]
        .align_y(iced::Alignment::Center);
        let checks = (self.page == Page::Dependencies).then(|| {
            row![
                text(&self.dependency_status).size(14).width(Length::Fill),
                cfg!(any(windows, target_os = "macos")).then(|| settings_action(
                    "Update all",
                    (!self.busy() && self.available_updates().next().is_some())
                        .then_some(Message::UpdateAll),
                    false,
                    96.
                )),
                settings_action(
                    if self.busy() {
                        if self.updating() {
                            "Updating…"
                        } else {
                            "Checking…"
                        }
                    } else {
                        "Check again"
                    },
                    (!self.busy()).then_some(Message::Check),
                    false,
                    112.
                )
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .padding(iced::Padding::default().right(26))
        });
        let body = match self.page {
            Page::Dependencies => self.dependency_page(),
            Page::About => self.about_page(),
            _ => self.preferences(),
        };
        column![
            tabs,
            checks,
            // Reserve the same margin even when a taller window hides the scrollbar.
            scrollable(
                container(body)
                    .width(Length::Fill)
                    .padding(iced::Padding::default().right(26))
            )
            .id("settings-body")
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(8).scroller_width(7)
            ))
            .style(scroll_style)
            .height(Length::Fill)
            .width(Length::Fill),
            (!self.settings_error.is_empty())
                .then(|| text(&self.settings_error).color(self.muted()).size(13)),
            column![
                iced::widget::rule::horizontal(1),
                row![
                    space::horizontal(),
                    settings_action(
                        "Cancel",
                        (!self.updating()).then_some(Message::Back),
                        false,
                        96.
                    ),
                    settings_action(
                        "Save",
                        (!self.updating()).then_some(Message::Save),
                        true,
                        96.
                    )
                ]
                .spacing(8)
            ]
            .spacing(16)
            .padding(iced::Padding::default().right(26))
        ]
        .spacing(14)
        .into()
    }

    fn about_page(&self) -> Element<'_, Message> {
        let platform = if cfg!(windows) {
            "Windows"
        } else if cfg!(target_os = "linux") {
            "Linux"
        } else {
            "macOS"
        };
        column![
            row![
                image(self.logo.clone()).width(48).height(48),
                column![
                    text("Linkdrop").size(22),
                    text(format!("Rust / Iced · {VERSION} · {platform}"))
                        .size(14)
                        .color(self.muted())
                ]
                .spacing(3)
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center),
            iced::widget::rule::horizontal(1),
            setting_row(
                "Linkdrop updates",
                if self.settings.check_updates && !self.release_status.is_empty() {
                    &self.release_status
                } else {
                    "See what's new on GitHub."
                },
                settings_action(
                    "View GitHub releases…",
                    Some(Message::ReleasePage),
                    false,
                    174.
                ),
                self.muted()
            ),
            column![
                checkbox(self.draft.check_updates)
                    .label("Check for a new version when Linkdrop starts")
                    .on_toggle(Message::CheckForUpdates),
                text("Sends one anonymous request to GitHub. No links or settings are shared.")
                    .size(13)
                    .color(self.muted())
            ]
            .spacing(6),
            text("Licensed under GNU GPL version 3 or later.")
                .size(13)
                .color(self.muted())
        ]
        .spacing(18)
        .into()
    }

    fn preferences(&self) -> Element<'_, Message> {
        let muted = self.muted();
        let mut content = column![text("General").size(18)].spacing(14);
        content = content.push(setting_row(
            "Appearance",
            "Choose the colour theme.",
            selector(THEME, &self.draft.theme, Message::Theme),
            muted,
        ));
        content = content
            .push(iced::widget::rule::horizontal(1))
            .push(text("Cookies & sign-in").size(18));
        content=content.push(text("Downloads start anonymously. Sign-in is only used for direct YouTube videos that need it.").size(14));
        content = content.push(setting_row(
            "Sign-in method",
            "Choose how to retry restricted videos.",
            selector(SIGNIN, &self.draft.sign_in, Message::SignIn),
            muted,
        ));
        if self.draft.sign_in == "Use my browser" {
            let selected = self
                .profiles
                .iter()
                .find(|p| p.path == std::path::Path::new(&self.draft.credential_path))
                .cloned();
            content = content.push(setting_row(
                "Detected profiles",
                "Firefox and LibreWolf — choose your browser profile.",
                pick_list(self.profiles.clone(), selected, Message::SelectProfile)
                    .placeholder("No profile selected")
                    .width(Length::Fill)
                    .text_size(14)
                    .padding([7, 10])
                    .style(picker_style)
                    .into(),
                muted,
            ));
            content = content.push(
                button(text("Refresh profiles").size(13))
                    .style(button::text)
                    .padding(0)
                    .on_press(Message::RefreshProfiles),
            );
            if self.profiles.is_empty() {
                content = content.push(
                    text("No supported profiles found. Browse to a profile manually.")
                        .size(13)
                        .color(muted),
                );
            }
        }
        if self.draft.sign_in != "No sign-in fallback" {
            content = content.push(
                text(if self.draft.sign_in == "Use my browser" {
                    "Firefox / LibreWolf profile (default browser context)"
                } else {
                    "Exported YouTube Netscape cookie file"
                })
                .size(14),
            );
            content = content.push(
                row![
                    text_input(
                        "Select a private file or profile",
                        &self.draft.credential_path
                    )
                    .on_input(Message::Credential)
                    .size(14)
                    .padding(7),
                    settings_action("Browse…", Some(Message::BrowseCredential), false, 105.)
                ]
                .spacing(10),
            );
            content = content.push(text("Saving allows future sign-in retries and explicit tests. Use your own dedicated profile or cookie file. Choose No sign-in fallback to revoke access.").size(13).color(muted));
            content = content.push(self.diagnostic(Purpose::TestSignIn));
        }
        content = content
            .push(iced::widget::rule::horizontal(1))
            .push(text("Advanced").size(18));
        content = content.push(setting_row(
            "Player client",
            "YouTube extraction only.",
            selector(CLIENTS, &self.draft.client, Message::Client),
            muted,
        ));
        content = content.push(
            checkbox(self.draft.alternative_clients)
                .label("Retry with alternative clients")
                .on_toggle(Message::Alternative),
        );
        content = content.push(
            checkbox(self.draft.diagnostics)
                .label("Detailed diagnostics (anonymous attempts only)")
                .on_toggle(Message::Diagnostics),
        );
        content = content.push(setting_row(
            "Video codec",
            "Source codec preference.",
            selector(VC, &self.draft.video_codec, Message::VideoCodec),
            muted,
        ));
        content = content.push(setting_row(
            "Audio codec",
            "Source codec preference.",
            selector(AC, &self.draft.audio_codec, Message::AudioCodec),
            muted,
        ));
        content = content.push(
            text("Choose MKV for VP9 / Opus video. Original audio avoids conversion.")
                .size(13)
                .color(muted),
        );
        content.push(self.diagnostic(Purpose::Inspect)).into()
    }
    fn dependency_page(&self) -> Element<'_, Message> {
        let mut rows = Column::new().spacing(12);
        for (index, t) in self.rows.iter().enumerate() {
            let url = match t.id {
                "yt-dlp" => "https://github.com/yt-dlp/yt-dlp",
                "ffmpeg" => "https://github.com/FFmpeg/FFmpeg",
                "deno" => "https://github.com/denoland/deno",
                "node" => "https://github.com/nodejs/node",
                _ => continue,
            };
            if index == 2 {
                rows = rows.push(column![
                    text("Optional for YouTube").size(16),
                    text("Some videos need a JavaScript runtime. Deno 2.3+ is preferred. Node.js 22+ also works. You only need one.").size(13).color(self.muted())
                ].spacing(3));
            }
            let status_color = if t.usable {
                rgb(if self.dark() { 0x60d8c5 } else { 0x00645b })
            } else {
                self.muted()
            };
            let mut info = column![
                row![
                    text(t.name).size(15),
                    text(if index < 2 { "Required" } else { "Optional" })
                        .size(12)
                        .color(self.muted()),
                    text(&t.version).size(12).color(self.muted())
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                text(&t.status).size(13).color(status_color)
            ]
            .spacing(3)
            .width(Length::Fill);
            if let Some(path) = &t.path {
                info = info.push(
                    text(path.display().to_string())
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .size(13)
                        .color(self.muted()),
                );
            }
            let mut controls = row![];
            if index == 2
                && cfg!(any(windows, target_os = "macos"))
                && !self.busy()
                && !dependencies::missing_install_indices(&self.rows, Install::Deno).is_empty()
            {
                controls = controls.push(settings_action(
                    "Install Deno",
                    Some(Message::InstallMissing(Install::Deno)),
                    false,
                    120.,
                ));
            }
            if t.package
                .as_ref()
                .is_some_and(|p| linkdrop_core::package_updates::upgrade_args(p).is_some())
            {
                controls = controls.push(settings_action(
                    "Update",
                    (!self.busy() && t.update == linkdrop_core::package_updates::Update::Available)
                        .then_some(Message::UpgradeDependency(index)),
                    false,
                    90.,
                ));
            }
            controls = controls.push(settings_action(
                "GitHub ↗",
                Some(Message::DependencyLink(url)),
                false,
                110.,
            ));
            rows = rows.push(
                row![info, controls.spacing(8)]
                    .spacing(16)
                    .align_y(iced::Alignment::Center),
            );
        }
        let elapsed = self.worker.as_ref().map(|w| w.started.elapsed().as_secs());
        let stats = match elapsed {
            Some(v) => format!(
                "{}{}Elapsed {:02}:{:02}",
                self.dependency_detail,
                if self.dependency_detail.is_empty() {
                    ""
                } else {
                    " · "
                },
                v / 60,
                v % 60
            ),
            None => self.dependency_detail.clone(),
        };
        let stalled = self.updating() && elapsed.is_some_and(|v| v >= 300);
        let instructions = if cfg!(windows) {
            "Missing tools can be installed with WinGet. Existing WinGet packages can be updated here."
        } else if cfg!(target_os = "macos") {
            "Missing tools can be installed with Homebrew, if installed."
        } else {
            "Use your distribution's APT, DNF or Pacman to install or update tools. Update checks use the local package catalog."
        };
        let install = (cfg!(windows) || cfg!(target_os = "macos"))
            && !dependencies::missing_install_indices(&self.rows, Install::Required).is_empty();
        let install = install && !self.busy();
        let mut page = column![
            row![
                text(instructions)
                    .size(13)
                    .color(self.muted())
                    .width(Length::Fill),
                install.then(|| settings_action(
                    "Install required",
                    Some(Message::InstallMissing(Install::Required)),
                    true,
                    145.
                ))
            ]
            .align_y(iced::Alignment::Center),
            progress_bar(0.0..=100.0, self.dependency_progress).girth(5),
            rows
        ]
        .spacing(12);
        if !stats.is_empty() {
            page = page.push(text(stats).size(13).color(self.muted()));
        }
        if stalled {
            page=page.push(text("Still waiting for the package manager. Check for installer or authorization prompts. Do not start another update or force-close the installer.").size(13).color(self.muted()));
        }
        page.push(text("Dependency details").size(15))
            .push(log_panel(&self.dependency_log, 120.0))
            .into()
    }
}

#[cfg(test)]
mod loading_bar_tests {
    use super::{bar_offset, BAR_PASS, BAR_SEGMENT, BAR_TRACK};

    #[test]
    fn starts_at_the_left_end() {
        assert_eq!(bar_offset(0., BAR_TRACK, BAR_SEGMENT), 0.);
    }

    #[test]
    fn reaches_the_right_end_at_half_a_cycle() {
        let right = BAR_TRACK - BAR_SEGMENT;
        assert!((bar_offset(BAR_PASS, BAR_TRACK, BAR_SEGMENT) - right).abs() < 0.01);
    }

    #[test]
    fn returns_to_the_left_end_at_a_full_cycle() {
        assert!(bar_offset(2. * BAR_PASS, BAR_TRACK, BAR_SEGMENT).abs() < 0.01);
    }

    #[test]
    fn never_leaves_the_track() {
        let right = BAR_TRACK - BAR_SEGMENT;
        // Twelve seconds of millisecond samples cover several full cycles.
        for step in 0..12_000 {
            let offset = bar_offset(step as f32 / 1000., BAR_TRACK, BAR_SEGMENT);
            assert!(
                (0. ..=right).contains(&offset),
                "{offset} px at {} ms",
                step
            );
        }
    }

    #[test]
    fn a_segment_as_wide_as_the_track_stays_put() {
        assert_eq!(bar_offset(0., BAR_TRACK, BAR_TRACK), 0.);
        assert_eq!(bar_offset(BAR_PASS, BAR_TRACK, BAR_TRACK + 1.), 0.);
    }
}
