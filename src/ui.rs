//! The window: chrome, pages, flyout and dialogs.

mod chrome;
mod dialogs;
mod pages;
mod settings;
mod usage_view;
mod widgets;

use eframe::egui;

use crate::theme;
use crate::{App, Tab};

pub const TITLE_H: f32 = 48.0;
pub const TABS_H: f32 = 36.0;
pub const STATUS_H: f32 = 34.0;
pub const PAD: f32 = 16.0;
pub const CARD_R: u8 = 10;
pub const BTN_R: u8 = 6;

impl App {
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // `DESK_SHOT_OPEN=light` previews the light appearance in a picture.
        let mode = if self.shot_wants("light") {
            theme::Mode::Light
        } else {
            theme::system_mode(&ctx)
        };
        if mode != self.mode {
            theme::apply(&ctx, mode);
            self.mode = mode;
        }
        let p = theme::palette(mode);

        self.title_bar(ui, &p);
        self.tab_bar(ui, &p);
        self.status_bar(ui, &p);

        egui::CentralPanel::no_frame()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin {
                left: PAD as i8,
                right: PAD as i8,
                top: 12,
                bottom: 12,
            }))
            .show(ui, |ui| {
                let shot_offset = self.shot_wants("updates").then_some(560.0);
                let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if let Some(y) = shot_offset {
                    area = area.vertical_scroll_offset(y);
                }
                area
                    .show(ui, |ui| match self.tab {
                        Tab::Profiles => self.profiles_page(ui, &p),
                        Tab::NewProfile => self.new_profile_page(ui, &p),
                        Tab::Settings => self.settings_page(ui, &p),
                    });
            });

        self.modals(&ctx, &p);
        self.usage_widget(&ctx, &p);
        self.toast_layer(&ctx, &p);
    }
}
