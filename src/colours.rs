use bevy::prelude::*;
use bevy_egui::egui;
use std::{fs, path::{Path, PathBuf}};

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Rgb([u8; 3]);

impl Rgb {
    pub fn ui(self) -> egui::Color32 {
        let [r,g,b] = self.0;
        egui::Color32::from_rgb(r,g,b)
    }
    pub fn scene(self) -> Color {
        let [r,g,b] = self.0;
        Color::srgb_u8(r,g,b)
    }
    pub fn linear(self) -> [f32;4] {
        let c = self.scene().to_linear();
        [c.red,c.green,c.blue,1.0]
    }
}

// Each entry defines a JSON key, a factory grey level and an editor control.
macro_rules! palette {
    ($($group:literal => { $($key:ident: $grey:literal),+ $(,)? }),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct Palette { $($(pub $key: Rgb,)+)+ }
        impl Default for Palette {
            fn default() -> Self { Self { $($($key: Rgb([$grey;3]),)+)+ } }
        }
        impl Palette {
            fn edit(&mut self, ui: &mut egui::Ui) {
                $(
                    ui.strong($group);
                    egui::Grid::new($group).num_columns(3).show(ui, |ui| {
                        $(
                            ui.color_edit_button_srgb(&mut self.$key.0);
                            ui.label(stringify!($key).replace('_'," "));
                            let [r,g,b] = self.$key.0;
                            ui.monospace(format!("#{r:02X}{g:02X}{b:02X}"));
                            ui.end_row();
                        )+
                    });
                    ui.separator();
                )+
            }
        }
    }
}

palette! {
    "Flight map" => {
        map_background:34, route:213, projection:89, start:250, finish:250,
        altitude_guide:196, grid_major:97, grid_minor:56, axes:191, map_label:240
    },
    "Aircraft and lighting" => {
        attitude_background:34, attitude_label:240, aircraft:209, nose_band:73,
        dorsal_stripe:104, sunlight:255, ambient:255
    },
    "Landscape" => {
        ground:29, ground_edge:42, near_ridge:61, valley:39, far_ridge:83,
        foothills:52, horizon:109, low_sky:94, middle_sky:61, upper_sky:36, zenith:25
    },
    "Interface" => {
        window:23, menu_bar:29, popups:31, telemetry:26, striped_rows:32,
        divider:49, divider_hover:105, border:62, text:192, strong_text:245,
        secondary_text:145, controls:58, hover:76, pressed:95, selection:92,
        selected_text:255, field:15, warning:210, error:245
    },
    "Playback" => {
        timeline:29, timeline_text:190, track:54, thumb:104, thumb_hover:145, thumb_drag:195
    }
}

impl Palette {
    pub fn style(&self, v: &mut egui::Visuals) {
        v.panel_fill = self.menu_bar.ui();
        v.window_fill = self.popups.ui();
        v.window_stroke.color = self.border.ui();
        v.extreme_bg_color = self.field.ui();
        v.faint_bg_color = self.striped_rows.ui();
        v.weak_text_color = Some(self.secondary_text.ui());
        v.selection.bg_fill = self.selection.ui();
        v.selection.stroke.color = self.selected_text.ui();
        v.warn_fg_color = self.warning.ui();
        v.error_fg_color = self.error.ui();
        v.hyperlink_color = self.strong_text.ui();
        let w = &mut v.widgets;
        for (widget, bg, fg) in [
            (&mut w.noninteractive,self.menu_bar,self.text),
            (&mut w.inactive,self.controls,self.text),
            (&mut w.hovered,self.hover,self.strong_text),
            (&mut w.active,self.pressed,self.strong_text),
            (&mut w.open,self.selection,self.selected_text),
        ] {
            widget.bg_fill = bg.ui();
            widget.weak_bg_fill = bg.ui();
            widget.bg_stroke.color = self.border.ui();
            widget.fg_stroke.color = fg.ui();
        }
    }
    pub fn slider(&self, v: &mut egui::Visuals) {
        v.widgets.inactive.bg_fill = self.track.ui();
        v.widgets.inactive.weak_bg_fill = self.thumb.ui();
        v.widgets.hovered.bg_fill = self.track.ui();
        v.widgets.hovered.weak_bg_fill = self.thumb_hover.ui();
        v.widgets.active.bg_fill = self.track.ui();
        v.widgets.active.weak_bg_fill = self.thumb_drag.ui();
    }
}

#[derive(Resource)]
pub struct Theme {
    pub current: Palette,
    saved: Palette,
    pub open: bool,
    path: PathBuf,
    pub message: String,
}

fn read(path: &Path) -> Result<Palette,String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&data).map_err(|e| e.to_string())
}

fn write(path: &Path, p: &Palette) -> Result<(),String> {
    let data = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp,data).map_err(|e| e.to_string())?;
    fs::rename(tmp,path).map_err(|e| e.to_string())
}

impl Default for Theme {
    fn default() -> Self {
        let project = Path::new(env!("CARGO_MANIFEST_DIR"));
        let path = if project.join("Cargo.toml").is_file() {
            project.join("colours.json")
        } else {
            std::env::current_exe().unwrap_or_default().with_file_name("colours.json")
        };
        let mut theme = Self { current: Palette::default(), saved: Palette::default(),
            open:false, path, message:String::new() };
        if theme.path.exists() { theme.reload(); } else { theme.save(); }
        theme
    }
}

impl Theme {
    fn save(&mut self) {
        self.message = match write(&self.path,&self.current) {
            Ok(()) => { self.saved = self.current; "Saved colours.json".into() }
            Err(e) => format!("Save failed: {e}"),
        };
    }
    fn reload(&mut self) {
        self.message = match read(&self.path) {
            Ok(p) => { self.saved = p; self.current = p; "Loaded colours.json".into() }
            Err(e) => format!("Keeping current colours. Load failed: {e}"),
        };
    }
    pub fn menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Colours", |ui| {
            if ui.button("Edit colours…").clicked() { self.open=true; ui.close(); }
            if ui.button("Save to JSON").clicked() { self.save(); self.open=true; ui.close(); }
            if ui.button("Reload JSON").clicked() { self.reload(); self.open=true; ui.close(); }
            if ui.button("Reset to grey").clicked() { self.reset(); self.open=true; ui.close(); }
        });
    }
    fn reset(&mut self) {
        self.current = Palette::default();
        self.message = "Grey preview. Save to keep.".into();
    }
    pub fn panel(&mut self, root: &mut egui::Ui) {
        if !self.open { return; }
        egui::Panel::right("palette").default_size(285.0).resizable(true).show(root, |ui| {
            // Keep recovery controls readable even if the user picks black on black.
            Palette::default().style(ui.visuals_mut());
            egui::Frame::new().fill(ui.visuals().window_fill).inner_margin(6).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Colours");
                    if ui.button("Close").clicked() { self.open = false; }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Save").clicked() { self.save(); }
                    if ui.button("Reload").clicked() { self.reload(); }
                    if ui.button("Undo edits").clicked() { self.current=self.saved; self.message.clear(); }
                    if ui.button("Reset grey").clicked() { self.reset(); }
                });
                ui.small(self.path.display().to_string());
                if self.current != self.saved { ui.label("Unsaved preview"); }
                ui.small(self.message.as_str());
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| self.current.edit(ui));
            });
        });
    }
}

#[test]
fn palette_round_trip_and_invalid_channel() {
    let p = Palette::default();
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<Palette>(&json).unwrap(),p);
    assert!(serde_json::from_str::<Palette>(r#"{"route":[256,0,0]}"#).is_err());
}
