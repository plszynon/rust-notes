#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, Key, RichText};
use std::{fs, path::PathBuf};

// New notes and the list of open tabs live in C:\Users\YOU\GlassNotes
fn notes_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    let dir = PathBuf::from(home).join("GlassNotes");
    let _ = fs::create_dir_all(&dir);
    dir
}

// One tab
struct Doc {
    path: PathBuf,
    text: String,
    dirty: bool,
}

impl Doc {
    fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
    // our own notes save themselves, other files only with Ctrl+S
    fn auto(&self) -> bool {
        self.path.parent() == Some(notes_dir().as_path())
    }
}

// whole-window see-through, done by Windows itself
#[cfg(windows)]
fn set_alpha(hwnd: isize, alpha: u8) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        SetWindowLongW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
    }
}
#[cfg(not(windows))]
fn set_alpha(_hwnd: isize, _alpha: u8) {}

#[derive(Clone, Copy, PartialEq)]
enum Cmd {
    New, Window, NewMd, Open, Save, SaveAs, SaveAll, Print, CloseTab, Quit,
    Undo, Cut, Copy, Paste, Delete, Clear, Bing, Find, Next, Prev, Replace, Goto, All, Date,
    ZoomIn, ZoomOut, ZoomReset,
}

#[derive(Clone, Copy, PartialEq)]
enum Bar { None, Find, Replace, Goto }

struct App {
    hwnd: isize,
    queue: Vec<egui::Event>, // keys sent to the editor
    jump: Option<(usize, usize)>,
    bar: Bar,
    query: String,
    with: String,
    status_bar: bool,
    wrap_lines: bool,
    mono: bool,

    docs: Vec<Doc>,
    active: usize,
    sel: (usize, usize), // selected characters
    cursor: usize,
    opacity: u8,
    zoom: u32,
    message: String,
    close_warned: Option<usize>,
}

impl App {
    fn new() -> Self {
        let mut app = App {
            hwnd: 0,
            queue: Vec::new(),
            jump: None,
            bar: Bar::None,
            query: String::new(),
            with: String::new(),
            status_bar: true,
            wrap_lines: true,
            mono: true,
            docs: Vec::new(),
            active: 0,
            sel: (0, 0),
            cursor: 0,
            opacity: 210,
            zoom: 100,
            message: String::new(),
            close_warned: None,
        };
        let paths: Vec<PathBuf> = match fs::read_to_string(notes_dir().join("session.lst")) {
            Ok(list) => list.lines().map(PathBuf::from).collect(),
            // first start: open notes made by the old version
            Err(_) => fs::read_dir(notes_dir())
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "txt"))
                .collect(),
        };
        for p in paths {
            app.load(p);
        }
        if app.docs.is_empty() {
            app.new_tab();
        }
        app.active = 0;
        app
    }

    fn remember(&self) {
        let list: Vec<String> = self.docs.iter().map(|d| d.path.display().to_string()).collect();
        let _ = fs::write(notes_dir().join("session.lst"), list.join("\n"));
    }

    fn switch(&mut self, i: usize) {
        self.active = i;
        self.sel = (0, 0);
        self.cursor = 0;
        self.close_warned = None;
        self.message.clear();
    }

    fn load(&mut self, path: PathBuf) {
        if let Some(i) = self.docs.iter().position(|d| d.path == path) {
            return self.switch(i);
        }
        match fs::read_to_string(&path) {
            Ok(text) => {
                let opened = path.display().to_string();
                let mut recent = vec![opened.clone()];
                recent.extend(Self::recent().into_iter().filter(|p| *p != opened).take(9));
                let _ = fs::write(notes_dir().join("recent.lst"), recent.join("\n"));
                self.docs.push(Doc { path, text, dirty: false });
                self.switch(self.docs.len() - 1);
                self.remember();
            }
            Err(e) => self.message = format!("Nie można otworzyć: {e}"),
        }
    }

    fn recent() -> Vec<String> {
        let list = fs::read_to_string(notes_dir().join("recent.lst")).unwrap_or_default();
        list.lines().map(String::from).collect()
    }

    fn new_tab(&mut self) {
        self.new_file("txt");
    }

    fn new_file(&mut self, ext: &str) {
        let mut n = 1;
        let path = loop {
            let p = notes_dir().join(format!("note{n:03}.{ext}"));
            if !p.exists() {
                break p;
            }
            n += 1;
        };
        let _ = fs::write(&path, "");
        self.load(path);
    }

    fn save(&mut self) {
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        match fs::write(&doc.path, &doc.text) {
            Ok(_) => {
                doc.dirty = false;
                self.message.clear();
            }
            Err(e) => self.message = format!("Nie można zapisać: {e}"),
        }
    }

    fn save_as(&mut self) {
        let name = self.docs[self.active].name();
        if let Some(path) = rfd::FileDialog::new().set_file_name(name).save_file() {
            self.docs[self.active].path = path;
            self.save();
            self.remember();
        }
    }

    fn close(&mut self, i: usize) {
        if self.docs[i].dirty && self.close_warned != Some(i) {
            self.switch(i);
            self.close_warned = Some(i);
            self.message = "Niezapisane! Ctrl+S zapisuje, × jeszcze raz porzuca".into();
            return;
        }
        self.docs.remove(i);
        let next = if i < self.active { self.active - 1 } else { self.active };
        if self.docs.is_empty() {
            self.new_tab();
        } else {
            self.switch(next.min(self.docs.len() - 1));
        }
        self.remember();
    }

    fn changed(&mut self) {
        self.docs[self.active].dirty = true;
        if self.docs[self.active].auto() {
            self.save();
        }
    }

    // put marks around the selected text (or at the cursor)
    fn wrap(&mut self, before: &str, after: &str) {
        let t = &self.docs[self.active].text;
        let byte = |n: usize| t.char_indices().nth(n).map_or(t.len(), |(i, _)| i);
        let (a, b) = (byte(self.sel.0), byte(self.sel.1));
        let new = format!("{}{before}{}{after}{}", &t[..a], &t[a..b], &t[b..]);
        self.docs[self.active].text = new;
        self.sel = (0, 0);
        self.changed();
    }

    fn run(&mut self, c: Cmd, ctx: &egui::Context) {
        use egui::{Event, Modifiers, ViewportCommand};
        let key = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let selected: String = self.docs[self.active].text.chars()
            .skip(self.sel.0).take(self.sel.1 - self.sel.0).collect();
        match c {
            Cmd::New => self.new_tab(),
            Cmd::NewMd => self.new_file("md"),
            Cmd::Window => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
            }
            Cmd::Open => {
                if let Some(p) = rfd::FileDialog::new().pick_file() {
                    self.load(p);
                }
            }
            Cmd::Save => self.save(),
            Cmd::SaveAs => self.save_as(),
            Cmd::SaveAll => {
                let back = self.active;
                for i in 0..self.docs.len() {
                    self.active = i;
                    self.save();
                }
                self.active = back;
            }
            // printing is handed over to Notepad
            Cmd::Print => {
                self.save();
                let _ = std::process::Command::new("notepad").arg("/p").arg(&self.docs[self.active].path).spawn();
            }
            Cmd::CloseTab => self.close(self.active),
            Cmd::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            Cmd::Undo => self.queue.push(key(Key::Z, Modifiers::COMMAND)),
            Cmd::Cut => self.queue.push(Event::Cut),
            Cmd::Copy => self.queue.push(Event::Copy),
            Cmd::Paste => {
                if let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                    self.queue.push(Event::Paste(t));
                }
            }
            Cmd::Delete => self.queue.push(key(Key::Delete, Modifiers::NONE)),
            Cmd::All => self.queue.push(key(Key::A, Modifiers::COMMAND)),
            Cmd::Date => {
                let now = chrono::Local::now().format("%H:%M %d.%m.%Y").to_string();
                self.queue.push(Event::Paste(now));
            }
            Cmd::Clear => {
                let d = &mut self.docs[self.active];
                d.text = d.text.replace("**", "").replace("~~", "").replace("# ", "");
                self.changed();
            }
            Cmd::Bing => {
                let q: String = selected.bytes().map(|b| format!("%{b:02X}")).collect();
                ctx.open_url(egui::OpenUrl::new_tab(format!("https://www.bing.com/search?q={q}")));
            }
            Cmd::Find => self.bar = Bar::Find,
            Cmd::Replace => self.bar = Bar::Replace,
            Cmd::Goto => self.bar = Bar::Goto,
            Cmd::Next => self.find(true),
            Cmd::Prev => self.find(false),
            Cmd::ZoomIn => self.zoom = (self.zoom + 10).min(300),
            Cmd::ZoomOut => self.zoom = self.zoom.saturating_sub(10).max(50),
            Cmd::ZoomReset => self.zoom = 100,
        }
    }

    fn find(&mut self, forward: bool) {
        if self.query.is_empty() {
            self.bar = Bar::Find;
            return;
        }
        let t = &self.docs[self.active].text;
        let hits: Vec<usize> = t.match_indices(&self.query).map(|(i, _)| t[..i].chars().count()).collect();
        let found = if forward {
            hits.iter().find(|&&h| h >= self.sel.1).or(hits.first())
        } else {
            hits.iter().rev().find(|&&h| h < self.sel.0).or(hits.last())
        };
        match found {
            Some(&h) => {
                self.jump = Some((h, h + self.query.chars().count()));
                self.sel = (h, h + self.query.chars().count());
                self.message.clear();
            }
            None => self.message = "Nie znaleziono".into(),
        }
    }

    fn item(&mut self, ui: &mut egui::Ui, label: &str, keys: &str, c: Cmd) {
        if ui.add(egui::Button::new(label).shortcut_text(keys)).clicked() {
            ui.close_menu();
            self.run(c, ui.ctx());
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        use Cmd::*;
        ui.menu_button("Plik", |ui| {
            ui.set_min_width(240.0);
            self.item(ui, "Nowa karta", "Ctrl+N", New);
            self.item(ui, "Nowe okno", "Ctrl+Shift+N", Window);
            self.item(ui, "Nowa karta Markdown", "", NewMd);
            self.item(ui, "Otwórz", "Ctrl+O", Open);
            ui.menu_button("Najnowsze", |ui| {
                for p in Self::recent() {
                    if ui.button(&p).clicked() {
                        ui.close_menu();
                        self.load(PathBuf::from(p));
                    }
                }
            });
            self.item(ui, "Zapisz", "Ctrl+S", Save);
            self.item(ui, "Zapisz jako", "Ctrl+Shift+S", SaveAs);
            self.item(ui, "Zapisz wszystkie", "Ctrl+Alt+S", SaveAll);
            ui.separator();
            self.item(ui, "Drukuj", "Ctrl+P", Print);
            ui.separator();
            self.item(ui, "Zamknij kartę", "Ctrl+W", CloseTab);
            self.item(ui, "Zamknij okno", "Ctrl+Shift+W", Quit);
            self.item(ui, "Wyjdź", "", Quit);
        });
        ui.menu_button("Edytuj", |ui| {
            ui.set_min_width(240.0);
            self.item(ui, "Cofnij", "Ctrl+Z", Undo);
            ui.separator();
            self.item(ui, "Wytnij", "Ctrl+X", Cut);
            self.item(ui, "Kopiuj", "Ctrl+C", Copy);
            self.item(ui, "Wklej", "Ctrl+V", Paste);
            self.item(ui, "Usuń", "Del", Delete);
            ui.separator();
            self.item(ui, "Wyczyść formatowanie", "", Clear);
            self.item(ui, "Wyszukaj za pomocą usługi Bing", "Ctrl+E", Bing);
            ui.separator();
            self.item(ui, "Znajdź", "Ctrl+F", Find);
            self.item(ui, "Znajdź następny", "F3", Next);
            self.item(ui, "Znajdź poprzedni", "Shift+F3", Prev);
            self.item(ui, "Zamień", "Ctrl+H", Replace);
            self.item(ui, "Przejdź do", "Ctrl+G", Goto);
            ui.separator();
            self.item(ui, "Zaznacz wszystko", "Ctrl+A", All);
            self.item(ui, "Godzina/data", "F5", Date);
            ui.separator();
            ui.menu_button("Czcionka", |ui| {
                ui.radio_value(&mut self.mono, true, "Terminal");
                ui.radio_value(&mut self.mono, false, "Zwykła");
                ui.add(egui::Slider::new(&mut self.zoom, 50..=300).text("rozmiar %"));
            });
        });
        ui.menu_button("Wyświetl", |ui| {
            ui.menu_button("Powiększenie", |ui| {
                self.item(ui, "Powiększ", "Ctrl +", ZoomIn);
                self.item(ui, "Pomniejsz", "Ctrl -", ZoomOut);
                self.item(ui, "Przywróć domyślne", "Ctrl 0", ZoomReset);
            });
            ui.checkbox(&mut self.status_bar, "Pasek stanu");
            ui.checkbox(&mut self.wrap_lines, "Zawijanie wierszy");
            ui.add(egui::Slider::new(&mut self.opacity, 60..=255).text("przezroczystość"));
        });
    }

    fn search_bar(&mut self, ui: &mut egui::Ui) {
        if self.bar == Bar::None {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(if self.bar == Bar::Goto { "Numer wiersza:" } else { "Znajdź:" });
            let enter = ui.text_edit_singleline(&mut self.query).lost_focus()
                && ui.input(|i| i.key_pressed(Key::Enter));
            if self.bar == Bar::Goto {
                if ui.button("Przejdź").clicked() || enter {
                    let n: usize = self.query.trim().parse().unwrap_or(1);
                    let at: usize = self.docs[self.active].text.split_inclusive('\n')
                        .take(n.saturating_sub(1)).map(|l| l.chars().count()).sum();
                    self.jump = Some((at, at));
                    self.query.clear();
                    self.bar = Bar::None;
                }
            } else if ui.button("Następny").clicked() || enter {
                self.find(true);
            }
            if self.bar == Bar::Replace {
                ui.label("Zamień na:");
                ui.text_edit_singleline(&mut self.with);
                if ui.button("Zamień wszystko").clicked() && !self.query.is_empty() {
                    let d = &mut self.docs[self.active];
                    d.text = d.text.replace(&self.query, &self.with);
                    self.sel = (0, 0);
                    self.changed();
                }
            }
            if ui.button("×").clicked() {
                self.bar = Bar::None;
            }
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        if ui.button("H1").clicked() {
            self.wrap("# ", "");
        }
        if ui.button("• Lista").clicked() {
            self.wrap("- ", "");
        }
        if ui.button(RichText::new(" B ").strong()).clicked() {
            self.wrap("**", "**");
        }
        if ui.button(RichText::new(" I ").italics()).clicked() {
            self.wrap("*", "*");
        }
        if ui.button(RichText::new(" S ").strikethrough()).clicked() {
            self.wrap("~~", "~~");
        }
        if ui.button("Link").clicked() {
            self.wrap("[", "](https://)");
        }
        if ui.button("Tabela").clicked() {
            self.wrap("\n| A | B |\n|---|---|\n|   |   |\n", "");
        }
        if ui.button("Wyczyść format").clicked() {
            self.run(Cmd::Clear, ui.ctx());
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        [0.1, 0.1, 0.1, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        set_alpha(self.hwnd, self.opacity);
        use egui::Modifiers as M;
        let cs = M::COMMAND | M::SHIFT;
        // longer combinations first
        for (m, k, c) in [
            (cs, Key::N, Cmd::Window), (cs, Key::S, Cmd::SaveAs), (cs, Key::W, Cmd::Quit),
            (M::COMMAND | M::ALT, Key::S, Cmd::SaveAll),
            (M::COMMAND, Key::N, Cmd::New), (M::COMMAND, Key::O, Cmd::Open), (M::COMMAND, Key::S, Cmd::Save),
            (M::COMMAND, Key::P, Cmd::Print), (M::COMMAND, Key::W, Cmd::CloseTab), (M::COMMAND, Key::E, Cmd::Bing),
            (M::COMMAND, Key::F, Cmd::Find), (M::COMMAND, Key::H, Cmd::Replace), (M::COMMAND, Key::G, Cmd::Goto),
            (M::SHIFT, Key::F3, Cmd::Prev), (M::NONE, Key::F3, Cmd::Next), (M::NONE, Key::F5, Cmd::Date),
            (M::COMMAND, Key::Plus, Cmd::ZoomIn), (M::COMMAND, Key::Minus, Cmd::ZoomOut), (M::COMMAND, Key::Num0, Cmd::ZoomReset),
        ] {
            if ctx.input_mut(|i| i.consume_key(m, k)) {
                self.run(c, ctx);
            }
        }
        // don't lose unsaved files when the window is closed
        if ctx.input(|i| i.viewport().close_requested()) {
            if let Some(i) = self.docs.iter().position(|d| d.dirty) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.switch(i);
                self.message = "Zapisz (Ctrl+S) albo zamknij kartę przed wyjściem".into();
            }
        }

        let glass = egui::Frame::none()
            .fill(Color32::from_gray(30))
            .inner_margin(6.0);

        egui::TopBottomPanel::top("top").frame(glass).show(ctx, |ui| {
            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut pick = None;
                    let mut close = None;
                    for (i, d) in self.docs.iter().enumerate() {
                        let dot = if d.dirty { " •" } else { "" };
                        if ui.selectable_label(i == self.active, d.name() + dot).clicked() {
                            pick = Some(i);
                        }
                        if ui.small_button("×").clicked() {
                            close = Some(i);
                        }
                        ui.separator();
                    }
                    if ui.button("+").clicked() {
                        self.new_tab();
                    }
                    if let Some(i) = pick {
                        self.switch(i);
                    }
                    if let Some(i) = close {
                        self.close(i);
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                self.menu(ui);
                ui.separator();
                self.toolbar(ui);
            });
            self.search_bar(ui);
        });

        egui::TopBottomPanel::bottom("status").frame(glass).show_animated(ctx, self.status_bar, |ui| {
            let text = &self.docs[self.active].text;
            let before: String = text.chars().take(self.cursor).collect();
            let line = before.matches('\n').count() + 1;
            let col = before.chars().rev().take_while(|c| *c != '\n').count() + 1;
            ui.horizontal(|ui| {
                ui.label(format!("Wiersz {line}, kolumna {col}"));
                ui.separator();
                ui.label(format!("{} znaków", text.chars().count()));
                ui.separator();
                ui.label(format!("{}%", self.zoom));
                ui.separator();
                ui.label("UTF-8");
                ui.colored_label(Color32::YELLOW, &self.message);
            });
        });

        egui::CentralPanel::default().frame(glass).show(ctx, |ui| {
            let id = egui::Id::new(&self.docs[self.active].path);
            let size = 15.0 * self.zoom as f32 / 100.0;
            let font = if self.mono { egui::FontId::monospace(size) } else { egui::FontId::proportional(size) };
            if let Some((a, b)) = self.jump {
                let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
                let range = egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b));
                state.cursor.set_char_range(Some(range));
                state.store(ctx, id);
                ctx.memory_mut(|m| m.request_focus(id));
            }
            if !self.queue.is_empty() {
                ctx.memory_mut(|m| m.request_focus(id));
                let events = std::mem::take(&mut self.queue);
                ctx.input_mut(|i| i.events.extend(events));
            }
            let scroll = if self.wrap_lines { egui::ScrollArea::vertical() } else { egui::ScrollArea::both() };
            scroll.id_salt(id).show(ui, |ui| {
                let mut edit = egui::TextEdit::multiline(&mut self.docs[self.active].text)
                    .id(id)
                    .font(font)
                    .text_color(Color32::WHITE)
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .desired_rows(30);
                // no wrapping = a layout with unlimited width
                let mono = self.mono;
                let mut long = move |ui: &egui::Ui, t: &str, _w: f32| {
                    let f = if mono { egui::FontId::monospace(size) } else { egui::FontId::proportional(size) };
                    ui.fonts(|x| x.layout_no_wrap(t.to_owned(), f, Color32::WHITE))
                };
                if !self.wrap_lines {
                    edit = edit.layouter(&mut long);
                }
                let out = edit.show(ui);
                if let Some((a, _)) = self.jump.take() {
                    let r = out.galley.pos_from_ccursor(egui::text::CCursor::new(a));
                    ui.scroll_to_rect(r.translate(out.galley_pos.to_vec2()), None);
                }
                if let Some(r) = out.cursor_range {
                    let range = r.as_sorted_char_range();
                    self.sel = (range.start, range.end);
                    self.cursor = r.primary.ccursor.index;
                }
                if out.response.changed() {
                    self.changed();
                }
            });
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "GlassNotes",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let mut app = App::new();
            if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) {
                app.hwnd = h.hwnd.get();
            }
            Ok(Box::new(app))
        }),
    )
}
