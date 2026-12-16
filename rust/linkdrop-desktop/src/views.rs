// SPDX-License-Identifier: GPL-3.0-or-later
//! Presentation only: render the current application state and emit messages.

use super::{rgb, App, Message, Page, CONTENT};
use iced::alignment::Horizontal;
use iced::widget::{
    button, checkbox, column, container, image, pick_list, progress_bar, row, scrollable, space,
    text, text_input, Column,
};
use iced::{Border, Color, Element, Length, Theme};
use linkdrop_core::dependencies;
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
        .padding([10, 10])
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
        container(control).width(280)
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

impl App {
    pub(super) fn view(&self) -> Element<'_, Message> {
        let body = match self.page {
            Page::Main => self.main_page(),
            Page::Settings => self.settings_page(),
            Page::Dependencies => self.dependency_page(),
        };
        // Center the capped content *inside* the full-width scroll viewport.
        let cap = (880.0 + (self.window_size.width - 1920.0).max(0.0) * 0.2).min(1120.0);
        scrollable(
            container(
                container(body)
                    .padding([if self.compact_details() { 14 } else { 22 }, 26])
                    .width(Length::Fill)
                    .max_width(cap),
            )
            .width(Length::Fill)
            .align_x(Horizontal::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
    fn compact_details(&self) -> bool {
        self.page == Page::Main && self.details && self.window_size.height < 670.
    }

    fn main_page(&self) -> Element<'_, Message> {
        let busy = self.downloading();
        let ready = self.can_start();
        let icon = image(image::Handle::from_bytes(if self.dark() {
            GEAR_DARK
        } else {
            GEAR_LIGHT
        }))
        .width(22)
        .height(22);
        let gear_btn = button(icon)
            .padding(7)
            .style(|theme, status| button_style(theme, status, false));
        let gear_btn = if busy {
            gear_btn
        } else {
            gear_btn.on_press(Message::ShowSettings)
        };
        let title = row![
            image(self.logo.clone()).width(46).height(46),
            text("Linkdrop").size(30),
            space::horizontal(),
            gear_btn
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center);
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
                text_input("", value).size(14).padding(10).into()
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
            title,
            (!compact).then(|| text(
                "Save video or audio from supported websites. Cookies are optional."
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
        layout = layout.push(text(&self.status).size(15)).push(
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
    fn settings_page(&self) -> Element<'_, Message> {
        let muted = self.muted();
        let mut content = Column::new().spacing(if self.tab == 2 { 8 } else { 10 });
        match self.tab {
            0 => {
                let dep_status: String = if self.busy() {
                    "Checking dependencies…".into()
                } else if !self.ready() {
                    "Required dependencies need attention".into()
                } else {
                    let updates = self
                        .rows
                        .iter()
                        .filter(|row| {
                            row.update == linkdrop_core::package_updates::Update::Available
                        })
                        .count();
                    if updates > 0 {
                        format!("{updates} dependency update(s) available")
                    } else {
                        "Required executables verified".into()
                    }
                };
                content = content.push(setting_row(
                    "Appearance",
                    "Choose the colour theme.",
                    selector(THEME, &self.draft.theme, Message::Theme),
                    muted,
                ));
                content = content.push(setting_row(
                    "Dependencies",
                    &dep_status,
                    action(
                        "Manage dependencies…",
                        (!self.downloading() && !self.updating()).then_some(Message::Dependencies),
                        false,
                    ),
                    muted,
                ));
                content = content.push(setting_row(
                    "Linkdrop updates",
                    &format!(
                        "{VERSION} — Rust {} preview",
                        if cfg!(windows) {
                            "Windows"
                        } else if cfg!(target_os = "linux") {
                            "Linux"
                        } else {
                            "macOS"
                        }
                    ),
                    action("View GitHub releases…", Some(Message::ReleasePage), false),
                    muted,
                ));
            }
            1 => {
                content=content.push(text("Linkdrop tries every download anonymously first. Save a sign-in method only for direct YouTube videos that require your account.").size(14));
                content = content.push(setting_row(
                    "Sign-in method",
                    "Optional and explicitly authorized.",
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
                            .padding([10, 10])
                            .style(picker_style)
                            .into(),
                        muted,
                    ));
                    content = content.push(fixed_action(
                        "Refresh profiles",
                        Some(Message::RefreshProfiles),
                        false,
                        150.,
                    ));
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
                            .padding(8),
                            fixed_action("Browse…", Some(Message::BrowseCredential), false, 105.)
                        ]
                        .spacing(10),
                    );
                    content=content.push(text("Saving authorizes future direct YouTube retries with this method. Do not share cookie files or use another person's browser profile.").size(13).color(muted));
                }
            }
            _ => {
                content = content.push(
                    text(
                        "Leave these settings unchanged unless troubleshooting a failed download.",
                    )
                    .size(14),
                );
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
                content = content.push(fixed_action(
                    "Inspect available formats",
                    (!self.busy() && self.ready()).then_some(Message::Inspect),
                    false,
                    235.,
                ));
            }
        }
        let tabs = row![
            section_action("General", Message::Tab(0), self.tab == 0, 125.),
            section_action("Cookies & sign-in", Message::Tab(1), self.tab == 1, 155.),
            section_action("Advanced", Message::Tab(2), self.tab == 2, 125.)
        ]
        .spacing(8);
        let mut page = column![text("Settings").size(25), tabs, content].spacing(15);
        if !self.detail.is_empty() {
            page = page.push(text(&self.detail).color(muted).size(13))
        }
        page.push(
            row![
                (self.tab == 1 && self.draft.sign_in != "No sign-in fallback").then(|| {
                    fixed_action(
                        "Save and test connection",
                        (!self.busy() && self.ready()).then_some(Message::Test),
                        false,
                        235.,
                    )
                }),
                space::horizontal(),
                fixed_action("Cancel", Some(Message::Back), false, 100.),
                fixed_action("Save", Some(Message::Save), true, 130.)
            ]
            .spacing(10),
        )
        .into()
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
            // Show the detected runtime(s), or one recommended option if neither works.
            if t.id == "node" && t.path.is_none() {
                continue;
            }
            if t.id == "deno"
                && t.path.is_none()
                && self.rows.get(3).is_some_and(|node| node.usable)
            {
                continue;
            }
            let status_color = if t.usable {
                rgb(if self.dark() { 0x60d8c5 } else { 0x00645b })
            } else {
                self.muted()
            };
            let mut info = column![
                row![
                    text(t.name).size(16),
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
            if t.package
                .as_ref()
                .is_some_and(|p| linkdrop_core::package_updates::upgrade_args(p).is_some())
            {
                controls = controls.push(fixed_action(
                    "Update",
                    (!self.busy() && t.update == linkdrop_core::package_updates::Update::Available)
                        .then_some(Message::UpgradeDependency(index)),
                    false,
                    90.,
                ));
            }
            controls = controls.push(fixed_action(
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
        let first = !self.settings.setup_complete;
        let instructions = if cfg!(windows) {
            "Missing tools can be installed with WinGet. Existing WinGet packages can be updated here."
        } else if cfg!(target_os = "macos") {
            "Missing tools can be installed with Homebrew, if installed."
        } else {
            "Use your distribution's APT, DNF or Pacman to install or update tools. Update checks use the local package catalog."
        };
        let install = (cfg!(windows) || cfg!(target_os = "macos"))
            && !dependencies::missing_install_indices(&self.rows).is_empty();
        let install = install && !self.busy();
        let mut page=column![text(if first{"Dependency setup"}else{"Manage dependencies"}).size(25),
            text("Existing tools are reused. Deno or Node.js is recommended for YouTube, but optional for other sites.").size(13).color(self.muted()),
            text(instructions).size(13).color(self.muted()),rows,
            text("Dependency details").size(15),log_panel(&self.dependency_log, 150.0),
            text(&self.dependency_status).size(15),progress_bar(0.0..=100.0,self.dependency_progress).girth(8)].spacing(12);
        if !stats.is_empty() {
            page = page.push(text(stats).size(13).color(self.muted()));
        }
        if stalled {
            page=page.push(text("Still waiting for the package manager. Check for installer or authorization prompts. Do not start another update or force-close the installer.").size(13).color(self.muted()));
        }
        page.push(
            row![
                fixed_action(
                    "Check again",
                    (!self.busy()).then_some(Message::Check),
                    !install,
                    116.
                ),
                if install {
                    fixed_action("Install missing", Some(Message::InstallMissing), true, 150.)
                } else {
                    space::horizontal().into()
                },
                space::horizontal(),
                fixed_action(
                    if self.updating() {
                        "Updating…"
                    } else if self.busy() {
                        "Cancel"
                    } else {
                        "Back"
                    },
                    if self.updating() {
                        None
                    } else if self.busy() {
                        Some(Message::Cancel)
                    } else {
                        (!first).then_some(Message::Back)
                    },
                    false,
                    100.
                )
            ]
            .spacing(8),
        )
        .into()
    }
}
