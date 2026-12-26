// Hide the black console window in the finished .exe
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::{fs, path::PathBuf};

// Notes are saved as normal .txt files in C:\Users\YOU\GlassNotes
fn notes_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    let dir = PathBuf::from(home).join("GlassNotes");
    let _ = fs::create_dir_all(&dir);
    dir
}

struct Notes {
    files: Vec<PathBuf>,
    current: Option<PathBuf>,
    text: String,
    opacity: u8, // 0 = invisible background, 255 = solid
    confirm_delete: bool,
    error: String,
}

impl Notes {
    fn new() -> Self {
        let mut app = Notes {
            files: Vec::new(),
            current: None,
            text: String::new(),
            opacity: 150,
            confirm_delete: false,
            error: String::new(),
        };
        app.reload();
        match app.files.first().cloned() {
            Some(first) => app.open(first),
            None => app.new_note(),
        }
        app
    }

    fn reload(&mut self) {
        self.files = fs::read_dir(notes_dir())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "txt"))
            .collect();
        self.files.sort();
    }

    fn open(&mut self, path: PathBuf) {
        self.confirm_delete = false;
        match fs::read_to_string(&path) {
            Ok(t) => {
                self.text = t;
                self.current = Some(path);
                self.error.clear();
            }
            Err(e) => self.error = format!("Cannot open: {e}"),
        }
    }

    fn save(&mut self) {
        if let Some(path) = &self.current {
            match fs::write(path, &self.text) {
                Ok(_) => self.error.clear(),
                Err(e) => self.error = format!("Cannot save: {e}"),
            }
        }
    }

    fn new_note(&mut self) {
        let mut n = 1;
        let path = loop {
            let p = notes_dir().join(format!("note{n:03}.txt"));
            if !p.exists() {
                break p;
            }
            n += 1;
        };
        self.text.clear();
        self.current = Some(path);
        self.confirm_delete = false;
        self.save();
        self.reload();
    }

    fn delete(&mut self) {
        if let Some(path) = self.current.take() {
            let _ = fs::remove_file(path);
        }
        self.text.clear();
        self.reload();
        match self.files.first().cloned() {
            Some(first) => self.open(first),
            None => self.new_note(),
        }
    }
}

// First line of a note is its title in the list
fn title(path: &PathBuf) -> String {
    let text = fs::read_to_string(path).unwrap_or_default();
    let line: String = text.lines().next().unwrap_or("").chars().take(20).collect();
    if line.trim().is_empty() { "(empty)".into() } else { line }
}

impl eframe::App for Notes {
    // This makes the window itself see-through
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::N)) {
            self.new_note();
        }

        let glass = egui::Frame::none()
            .fill(egui::Color32::from_black_alpha(self.opacity))
            .inner_margin(10.0);

        egui::SidePanel::left("list").frame(glass).default_width(180.0).show(ctx, |ui| {
            if ui.button("+ new (Ctrl+N)").clicked() {
                self.new_note();
            }
            ui.label("background");
            ui.add(egui::Slider::new(&mut self.opacity, 20..=255).show_value(false));
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for path in self.files.clone() {
                    let selected = self.current.as_ref() == Some(&path);
                    if ui.selectable_label(selected, title(&path)).clicked() {
                        self.open(path);
                    }
                }
            });
        });

        egui::CentralPanel::default().frame(glass).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.confirm_delete {
                    ui.label("Delete this note?");
                    if ui.button("yes").clicked() {
                        self.delete();
                        self.confirm_delete = false;
                    }
                    if ui.button("no").clicked() {
                        self.confirm_delete = false;
                    }
                } else if ui.button("delete").clicked() {
                    self.confirm_delete = true;
                }
                ui.colored_label(egui::Color32::RED, &self.error);
            });
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                let editor = egui::TextEdit::multiline(&mut self.text)
                    .font(egui::TextStyle::Monospace)
                    .text_color(egui::Color32::from_rgb(120, 255, 120))
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .desired_rows(30);
                // saves automatically every time you type
                if ui.add(editor).changed() {
                    self.save();
                }
            });
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([800.0, 500.0])
            .with_transparent(true),
        ..Default::default()
    };
    eframe::run_native(
        "GlassNotes",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(Notes::new()))
        }),
    )
}
