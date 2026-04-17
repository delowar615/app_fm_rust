#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Serialize, Deserialize, Clone)]
struct AppConfig {
    icon_size: f32,
}

impl Default for AppConfig {
    fn default() -> Self { Self { icon_size: 64.0 } }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 750.0])
            .with_title("Dolphin Rust Explorer"),
        ..Default::default()
    };
    eframe::run_native(
        "Dolphin Rust",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(FileExplorerApp::new()))
        }),
    )
}

// Починили варнинг с лайфтаймом <'_>
fn get_icon(item: &FileItem) -> egui::ImageSource<'static> {
    if item.is_dir {
        return egui::include_image!("../assets/icons/folder.svg");
    }

    let ext = item.name.split('.').last().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" => egui::include_image!("../assets/icons/image-x-generic.svg"),
        "mp4" | "mkv" | "avi" | "mov" => egui::include_image!("../assets/icons/video-x-generic.svg"),
        "mp3" | "wav" | "flac" | "ogg" => egui::include_image!("../assets/icons/audio-x-generic.svg"),
        "zip" | "rar" | "7z" | "tar" => egui::include_image!("../assets/icons/package-x-generic.svg"),
        _ => egui::include_image!("../assets/icons/text-x-generic.svg"),
    }
}

struct ThumbnailCache {
    textures: Arc<Mutex<HashMap<PathBuf, egui::TextureHandle>>>,
}

impl ThumbnailCache {
    fn new() -> Self { Self { textures: Arc::new(Mutex::new(HashMap::new())) } }

    fn get_or_load(&self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
        let cache = self.textures.lock().unwrap();
        if let Some(tex) = cache.get(path) {
            return Some(tex.clone());
        }

        let path_buf = path.to_path_buf();
        let textures_arc = self.textures.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            if let Ok(img) = image::open(&path_buf) {
                let size = [img.width() as usize, img.height() as usize];
                let pixels = img.to_rgba8();
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_flat_samples().as_slice());
                let tex = ctx_clone.load_texture(path_buf.to_string_lossy(), color_image, Default::default());
                let mut cache = textures_arc.lock().unwrap();
                cache.insert(path_buf, tex);
                ctx_clone.request_repaint();
            }
        });
        None
    }
}

#[derive(Clone)]
struct FileItem {
    name: String,
    path: PathBuf,
    is_dir: bool,
}

struct AppState {
    current_path: PathBuf,
    files: Vec<FileItem>,
    history: Vec<PathBuf>,
    selected_file: Option<PathBuf>,
}

impl AppState {
    fn navigate_to(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.history.push(self.current_path.clone());
            self.current_path = path;
            self.refresh();
        }
    }
    fn refresh(&mut self) {
        self.files.clear();
        if let Ok(entries) = fs::read_dir(&self.current_path) {
            for entry in entries.flatten() {
                let p = entry.path();
                self.files.push(FileItem {
                    name: p.file_name().unwrap_or_default().to_string_lossy().to_string(),
                    is_dir: p.is_dir(),
                    path: p,
                });
            }
            self.files.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        }
    }
}

struct FileExplorerApp {
    state: AppState,
    thumb_cache: ThumbnailCache,
    search_query: String,
    config: AppConfig,
}

impl FileExplorerApp {
    fn new() -> Self {
        let config: AppConfig = confy::load("dolphin_rust", "config").unwrap_or_default();
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\"));
        let mut state = AppState {
            current_path: home,
            files: Vec::new(),
            history: Vec::new(),
            selected_file: None,
        };
        state.refresh();
        Self { state, thumb_cache: ThumbnailCache::new(), search_query: String::new(), config }
    }
}

impl eframe::App for FileExplorerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.set_visuals(egui::Visuals::dark());

        // DRAG-IN: Из Windows в прогу
        ctx.input(|i| {
            if !i.raw.dropped_files.is_empty() {
                for dropped in i.raw.dropped_files.iter() {
                    if let Some(path) = &dropped.path {
                        let mut dest = self.state.current_path.clone();
                        if let Some(name) = path.file_name() {
                            dest.push(name);
                            let _ = fs::copy(path, &dest);
                        }
                    }
                }
                self.state.refresh();
            }
        });

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("⬅").clicked() {
                    if let Some(prev) = self.state.history.pop() {
                        self.state.current_path = prev; self.state.refresh();
                    }
                }
                if ui.button("🔄").clicked() { self.state.refresh(); }
                ui.separator();
                ui.label("Масштаб:");
                if ui.add(egui::Slider::new(&mut self.config.icon_size, 32.0..=128.0).show_value(false)).changed() {
                    let _ = confy::store("dolphin_rust", "config", &self.config);
                }
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.search_query).hint_text("🔍 Поиск..."));
                });
            });
            ui.add_space(8.0);
        });

        egui::SidePanel::left("places").width_range(160.0..=200.0).show(ctx, |ui| {
            ui.add_space(10.0);
            ui.label(egui::RichText::new(" МЕСТА").color(egui::Color32::GRAY).size(11.0));
            ui.add_space(5.0);
            let shortcuts = [("🏠 Домой", dirs::home_dir()), ("🖥 Рабочий стол", dirs::desktop_dir()), ("📥 Загрузки", dirs::download_dir())];
            for (name, path_opt) in shortcuts {
                if let Some(path) = path_opt {
                    if ui.selectable_label(self.state.current_path == path, name).clicked() { self.state.navigate_to(path); }
                }
            }
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.ui_grid(ui);
        });
    }
}

impl FileExplorerApp {
    fn ui_grid(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("grid").show(ui, |ui| {
            let files = self.state.files.clone();
            let mut next_path = None;
            let mut move_action = None;
            let dnd_id = egui::Id::new("dnd_payload");

            let icon_size = self.config.icon_size;
            let item_width = icon_size + 40.0;
            let item_height = icon_size + 60.0;

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                let filter = self.search_query.to_lowercase();

                for file in &files {
                    if !file.name.to_lowercase().contains(&filter) { continue; }

                    let is_selected = self.state.selected_file.as_ref() == Some(&file.path);
                    let (rect, response) = ui.allocate_at_least(egui::vec2(item_width, item_height), egui::Sense::click_and_drag());

                    // ВНУТРЕННИЙ DND (Drag)
                    if response.drag_started() {
                        ui.ctx().data_mut(|d| d.insert_temp(dnd_id, file.path.clone()));
                    }

                    // ВНУТРЕННИЙ DND (Drop)
                    let dragged_path: Option<PathBuf> = ui.ctx().data(|d| d.get_temp(dnd_id));
                    let is_drop_target = file.is_dir && response.hovered() && dragged_path.is_some();
                    if is_drop_target && ui.input(|i| i.pointer.any_released()) {
                        if let Some(from) = dragged_path {
                            if from != file.path { move_action = Some((from, file.path.clone())); }
                        }
                    }

                    // ВИЗУАЛ
                    let is_dragging_this = ui.ctx().is_being_dragged(response.id);
                    let fill = if is_drop_target { egui::Color32::from_rgba_unmultiplied(0, 255, 0, 20) }
                               else if is_selected || is_dragging_this { egui::Color32::from_rgba_unmultiplied(61, 174, 233, 40) }
                               else { egui::Color32::TRANSPARENT };
                    ui.painter().rect_filled(rect, 4.0, fill);

                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    child.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(icon_size, icon_size), egui::Sense::hover());
                        
                        let mut thumb_loaded = false;
                        if !file.is_dir {
                             if let Some(tex) = self.thumb_cache.get_or_load(ui.ctx(), &file.path) {
                                 ui.put(icon_rect, egui::Image::new(&tex).fit_to_exact_size(egui::vec2(icon_size, icon_size)));
                                 thumb_loaded = true;
                             }
                        }
                        if !thumb_loaded {
                            ui.put(icon_rect, egui::Image::new(get_icon(file)).fit_to_exact_size(egui::vec2(icon_size, icon_size)));
                        }
                        
                        ui.add_space(4.0);
                        ui.allocate_ui(egui::vec2(item_width - 10.0, 32.0), |ui| {
                            ui.centered_and_justified(|ui| {
                                ui.add(egui::Label::new(&file.name).truncate());
                            });
                        });
                    });

                    // ФАНТОМ (летит за мышкой)
                    if is_dragging_this {
                        if let Some(pos) = ui.ctx().pointer_interact_pos() {
                            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("dnd_ghost")));
                            painter.text(pos + egui::vec2(15.0, 15.0), egui::Align2::LEFT_TOP, &file.name, egui::FontId::proportional(14.0), egui::Color32::WHITE);
                        }
                    }

                    if response.clicked() { self.state.selected_file = Some(file.path.clone()); }
                    if response.double_clicked() {
                        if file.is_dir { next_path = Some(file.path.clone()); }
                        else { let _ = opener::open(&file.path); }
                    }
                    
                    response.context_menu(|ui| {
                        if ui.button("🗑 В корзину").clicked() {
                            let _ = trash::delete(&file.path); self.state.refresh(); ui.close_menu();
                        }
                    });
                }
            });

            if let Some((from, to)) = move_action {
                let mut dest = to; dest.push(from.file_name().unwrap());
                if let Ok(_) = fs::rename(&from, &dest) { self.state.refresh(); }
            }
            if let Some(p) = next_path { self.state.navigate_to(p); }
        });
    }
}
