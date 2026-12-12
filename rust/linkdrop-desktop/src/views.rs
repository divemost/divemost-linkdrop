// SPDX-License-Identifier: GPL-3.0-or-later
//! Presentation only: render the current application state and emit messages.

use super::{rgb, App, Message, Page, CONTENT};
use iced::alignment::Horizontal;
use iced::widget::{
    button, checkbox, column, container, image, pick_list, progress_bar, row, scrollable, space,
    text, text_input, Column,
};
use iced::{Color, Element, Length};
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
        .padding(8)
        .into()
}

fn action<'a>(label: &str, message: Option<Message>, primary: bool) -> Element<'a, Message> {
    let control = button(text(label.to_owned()).align_x(Horizontal::Center))
        .width(Length::Fill)
        .padding([9, 12])
        .style(if primary {
            button::primary
        } else {
            button::secondary
        });
    match message {
        Some(message) => control.on_press(message).into(),
        None => control.into(),
    }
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
        container(control).width(235)
    ]
    .spacing(24)
    .align_y(iced::Alignment::Center)
    .padding([10, 0])
    .into()
}

fn field<'a>(label: &str, control: Element<'a, Message>) -> Element<'a, Message> {
    column![text(label.to_owned()).size(13), control]
        .spacing(5)
        .width(Length::Fill)
        .into()
}

/// Keep the same log appearance for downloads and dependency operations.
fn log_panel(log: &VecDeque<String>, height: f32) -> Element<'_, Message> {
    let lines = log
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    container(scrollable(text(lines).size(12)).height(height))
        .padding(8)
        .style(container::rounded_box)
        .into()
}

impl App {
    pub(super) fn view(&self) -> Element<'_, Message> {
        let body = match self.page {
            Page::Main => self.main_page(),
            Page::Settings => self.settings_page(),
            Page::Dependencies => self.dependency_page(),
        };
        // Same centered width cap and compact form as the Windows reference.
        container(
            scrollable(
                container(body)
                    .padding([22, 26])
                    .width(Length::Fill)
                    .max_width(880),
            )
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Center)
        .into()
    }
    fn main_page(&self) -> Element<'_, Message> {
        let busy = self.downloading();
        let ready = self.ready() && !self.busy();
        let icon = image(image::Handle::from_bytes(if self.dark() {
            GEAR_DARK
        } else {
            GEAR_LIGHT
        }))
        .width(20)
        .height(20);
        let gear_btn = button(icon).padding(7).style(button::secondary);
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
        let fields = row![
            field(
                "Content",
                selector(CONTENT, &self.content, Message::Content)
            ),
            field(
                "Format",
                selector(self.formats(), &self.format, Message::Format)
            ),
            field(
                if self.content == "Audio only" {
                    "Encoding quality"
                } else {
                    "Maximum resolution"
                },
                selector(self.qualities(), &self.quality, Message::Quality)
            )
        ]
        .spacing(12);
        // Freeze format changes while downloading by rendering the selected values.
        let fields: Element<'_, Message> = if busy {
            row![
                field("Content", text(&self.content).into()),
                field("Format", text(&self.format).into()),
                field("Quality", text(&self.quality).into())
            ]
            .spacing(12)
            .into()
        } else {
            fields.into()
        };
        let mut layout = column![
            title,
            text("Save video or audio from supported websites. YouTube sign-in is optional.")
                .size(13)
                .color(self.muted()),
            text("Video links (separate with commas)").size(15),
            row![
                url,
                fixed_action("Paste", (!busy).then_some(Message::Paste), false, 86.)
            ]
            .spacing(10),
            text("Download settings").size(15),
            fields,
            text("Save to").size(15),
            row![
                folder,
                fixed_action("Browse…", (!busy).then_some(Message::Browse), false, 106.)
            ]
            .spacing(10),
            button(
                text(if self.details {
                    "⌄  Download details"
                } else {
                    "›  Download details"
                })
                .size(14)
            )
            .on_press(Message::ToggleDetails)
            .style(button::text)
            .padding([6, 0])
        ]
        .spacing(10);
        if self.details {
            layout = layout.push(log_panel(&self.log, 190.0));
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
        let mut content = Column::new().spacing(10);
        match self.tab {
            0 => {
                let dep_status: String = if self.busy() {
                    "Checking dependencies…".into()
                } else if !self.ready() {
                    "Required dependencies need attention".into()
                } else {
                    "Required executables verified".into()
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
                        (!self.busy()).then_some(Message::Dependencies),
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
                    content = content.push(fixed_action(
                        "Save and test connection",
                        (!self.busy() && self.ready()).then_some(Message::Test),
                        false,
                        235.,
                    ));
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
            fixed_action("General", Some(Message::Tab(0)), self.tab == 0, 125.),
            fixed_action(
                "YouTube sign-in",
                Some(Message::Tab(1)),
                self.tab == 1,
                155.
            ),
            fixed_action("Advanced", Some(Message::Tab(2)), self.tab == 2, 125.)
        ]
        .spacing(8);
        let mut page = column![text("Settings").size(25), tabs, content].spacing(15);
        if !self.detail.is_empty() {
            page = page.push(text(&self.detail).color(muted).size(13))
        }
        page.push(
            row![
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
                _ => continue,
            };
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
                        .size(11)
                        .color(self.muted()),
                );
            }
            let mut controls = row![];
            if !t.approval.is_empty() {
                controls = controls.push(fixed_action(
                    "Approve…",
                    (!self.busy()).then_some(Message::ApproveDependency(index)),
                    false,
                    110.,
                ));
            }
            if t.package.is_some() {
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
        if let Some(id) = &self.manager_approval {
            let info = column![
                text("Optional package manager").size(15),
                text(id.path.display().to_string())
                    .size(11)
                    .color(self.muted()),
                text("Approve to enable package-manager update checks.")
                    .size(13)
                    .color(self.muted())
            ]
            .spacing(3)
            .width(Length::Fill);
            rows = rows.push(
                row![
                    info,
                    fixed_action(
                        "Approve…",
                        (!self.busy()).then_some(Message::ApproveManager),
                        false,
                        110.
                    )
                ]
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
            "WinGet packages can be updated here when ownership is verified."
        } else {
            "Homebrew packages can be updated here when ownership is verified."
        };
        let mut page=column![text(if first{"Dependency setup"}else{"Manage dependencies"}).size(25),
            text("Linkdrop reuses installed tools. Approve recognized executables before first use or after replacement. Install missing tools yourself.").size(13).color(self.muted()),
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
                    true,
                    116.
                ),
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
