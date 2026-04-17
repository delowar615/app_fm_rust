use eframe::egui;
use std::path::{Path, PathBuf};
use std::fs;
use std::collections::HashMap;
use std::time::{SystemTime, Duration};

// --- Структуры данных ---

#[derive(Debug, Clone)]
struct FileInfo {
    name: String,
    path: PathBuf,
    is_dir: bool,
}

// Кэш для хранения загруженных миниатюр
struct ThumbCache {
    textures: HashMap<PathBuf, egui::TextureHandle>,
    last_cleanup: SystemTime,
}

impl ThumbCache {
    fn new() -> Self {
        Self {
            textures: HashMap::new(),
            last_cleanup: SystemTime::now(),
        }
    }

    // Получает или создает текстуру для файла
    fn get_or_load(&mut self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
        if let Some(tex) = self.textures.get(path) {
            return Some(tex.clone());
        }

        // Пробую загрузить изображение
        if let Ok(img) = image::open(path) {
            // Ресайзим до 128px по наибольшей стороне для производительности
            let thumb = img.thumbnail(128, 128);
            
            // Конвертируем в RGBA8
            let rgba = thumb.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            
            // FIX: Сохраняем samples в переменную, чтобы продлить время жизни
            let samples = rgba.as_flat_samples();
            let pixels = samples.as_slice();
            
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, pixels);
            let texture = ctx.load_texture(
                format!("thumb_{}", path.file_name()?.to_string_lossy()),
                color_image,
                egui::TextureOptions::LINEAR,
            );
            
            self.textures.insert(path.to_path_buf(), texture.clone());
            return Some(texture);
        }
        
        None
    }

    fn cleanup(&mut self) {
        let now = SystemTime::now();
        if now.duration_since(self.last_cleanup).unwrap_or(Duration::ZERO) > Duration::from_secs(60) {
            self.last_cleanup = now;
        }
    }
}

#[derive(Debug, Clone)]
struct AppState {
    current_path: PathBuf,
    history: Vec<PathBuf>,
    history_index: usize,
    files: Vec<FileInfo>,
    selected_file: Option<PathBuf>,
    error_message: Option<String>,
}

impl AppState {
    fn new() -> Self {
        let start_path = std::env::var("USERPROFILE")
            .map(|p| PathBuf::from(p))
            .unwrap_or_else(|_| PathBuf::from("C:\\"));
            
        let mut app = Self {
            current_path: start_path.clone(),
            history: vec![start_path],
            history_index: 0,
            files: Vec::new(),
            selected_file: None,
            error_message: None,
        };
        app.load_files();
        app
    }

    fn load_files(&mut self) {
        self.selected_file = None;
        self.error_message = None;
        
        match fs::read_dir(&self.current_path) {
            Ok(entries) => {
                let mut files: Vec<FileInfo> = entries
                    .filter_map(|e| e.ok())
                    .map(|entry| {
                        let path = entry.path();
                        let is_dir = path.is_dir();
                        FileInfo {
                            name: entry.file_name().to_string_lossy().to_string(),
                            path,
                            is_dir,
                        }
                    })
                    .collect();
                
                files.sort_by(|a, b| {
                    b.is_dir.cmp(&a.is_dir)
                        .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
                
                self.files = files;
            }
            Err(e) => {
                self.error_message = Some(format!("Ошибка доступа: {}", e));
                self.files.clear();
            }
        }
    }

    fn navigate_to(&mut self, path: PathBuf) {
        if !path.is_dir() { return; }
        if self.history_index < self.history.len() - 1 {
            self.history.drain((self.history_index + 1)..);
        }
        self.current_path = path.clone();
        self.history.push(path);
        self.history_index = self.history.len() - 1;
        self.load_files();
    }

    fn go_back(&mut self) {
        if self.history_index > 0 {
            self.history_index -= 1;
            self.current_path = self.history[self.history_index].clone();
            self.load_files();
        }
    }

    fn go_forward(&mut self) {
        if self.history_index < self.history.len() - 1 {
            self.history_index += 1;
            self.current_path = self.history[self.history_index].clone();
            self.load_files();
        }
    }

    fn go_up(&mut self) {
        if let Some(parent) = self.current_path.parent() {
            self.navigate_to(parent.to_path_buf());
        }
    }
}

// --- Основа---

struct FileExplorerApp {
    state: AppState,
    thumb_cache: ThumbCache,
}

impl FileExplorerApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        let bg_dark = egui::Color32::from_rgb(27, 30, 32);
        let bg_panel = egui::Color32::from_rgb(35, 38, 41);
        let bg_toolbar = egui::Color32::from_rgb(42, 46, 50);
        let accent = egui::Color32::from_rgb(61, 174, 233);
        let text_main = egui::Color32::from_rgb(239, 240, 241);

        style.visuals.window_fill = bg_dark;
        style.visuals.panel_fill = bg_dark;
        style.visuals.extreme_bg_color = bg_dark;
        style.visuals.widgets.noninteractive.bg_fill = bg_panel;
        style.visuals.widgets.inactive.bg_fill = bg_toolbar;
        style.visuals.widgets.active.bg_fill = accent;
        style.visuals.override_text_color = Some(text_main);
        style.visuals.hyperlink_color = accent;
        style.visuals.selection.bg_fill = accent.linear_multiply(0.4);
        style.visuals.window_stroke = egui::Stroke::NONE;
        
        cc.egui_ctx.set_style(style);
        
        Self {
            state: AppState::new(),
            thumb_cache: ThumbCache::new(),
        }
    }

    fn ui_sidebar(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            ui.label(egui::RichText::new("PLACES").size(10.0).color(egui::Color32::from_gray(127)));
        });
        ui.add_space(5.0);

        let home = std::env::var("USERPROFILE").ok().map(PathBuf::from);
        let downloads = home.as_ref().map(|p| p.join("Downloads"));
        let documents = home.as_ref().map(|p| p.join("Documents"));
        let pictures = home.as_ref().map(|p| p.join("Pictures"));

        let places = [
            ("🏠 Home", home),
            ("📥 Downloads", downloads),
            ("📂 Documents", documents),
            ("🖼️ Pictures", pictures),
        ];

        for (label, path_opt) in places.iter() {
            if let Some(path) = path_opt {
                if !path.exists() { continue; }
                let is_current = self.state.current_path == *path;
                let bg = if is_current { egui::Color32::from_rgb(61, 174, 233) } else { egui::Color32::TRANSPARENT };
                let text_color = if is_current { egui::Color32::WHITE } else { egui::Color32::from_rgb(189, 195, 199) };
                
                let btn = egui::Button::new(egui::RichText::new(*label).size(13.0).color(text_color))
                    .fill(bg).stroke(egui::Stroke::NONE);
                
                if ui.add(btn).clicked() {
                    self.state.navigate_to(path.clone());
                }
            }
        }
    }

    fn ui_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let back_enabled = self.state.history_index > 0;
            let forward_enabled = self.state.history_index < self.state.history.len() - 1;

            ui.add_enabled_ui(back_enabled, |ui| { if ui.button("⬅").clicked() { self.state.go_back(); } });
            ui.add_enabled_ui(forward_enabled, |ui| { if ui.button("➡").clicked() { self.state.go_forward(); } });
            if ui.button("⬆").clicked() { self.state.go_up(); }
            if ui.button("🔄").clicked() { self.state.load_files(); }
            ui.separator();

            let parts: Vec<_> = self.state.current_path.components().collect();
            let mut crumbs = Vec::new();
            let mut cumulative_path = PathBuf::new();
            for (i, component) in parts.iter().enumerate() {
                cumulative_path.push(component);
                crumbs.push((component.as_os_str().to_string_lossy().to_string(), cumulative_path.clone(), i == parts.len() - 1));
            }

            ui.horizontal_wrapped(|ui| {
                for (name, path, is_last) in crumbs {
                    let color = if is_last { egui::Color32::from_rgb(239, 240, 241) } else { egui::Color32::from_rgb(61, 174, 233) };
                    let btn = egui::Button::new(egui::RichText::new(name).color(color).size(12.0))
                        .fill(egui::Color32::TRANSPARENT).stroke(egui::Stroke::NONE);
                    if ui.add(btn).clicked() && !is_last { self.state.navigate_to(path); }
                    if !is_last { ui.label(egui::RichText::new(">").color(egui::Color32::from_gray(85)).size(12.0)); }
                }
            });
        });
    }

    fn ui_statusbar(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("{} элементов", self.state.files.len())).size(11.0).color(egui::Color32::from_gray(127)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(self.state.current_path.to_string_lossy().to_string()).size(11.0).color(egui::Color32::from_gray(127)));
            });
        });
    }

// 1. Метод отрисовки папки (обязательно добавь его, иначе будет ошибка E0599)
    fn paint_custom_folder(&self, ui: &mut egui::Ui, rect: egui::Rect) {
        let painter = ui.painter();
        let folder_color = egui::Color32::from_rgb(246, 183, 60);
        let f_rect = rect.shrink(5.0);
        let mut tab_rect = f_rect;
        tab_rect.max.y = f_rect.min.y + 10.0;
        tab_rect.max.x = f_rect.min.x + 25.0;
        painter.rect_filled(tab_rect, 2.0, folder_color);
        painter.rect_filled(f_rect, 2.0, folder_color);
    }

    // 2. Исправленная основная сетка
    fn ui_grid(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("main_grid_scroll").show(ui, |ui| {
            let item_width = 110.0;
            let item_height = 140.0;
            let gap = 15.0;
        
            let files = self.state.files.clone();
            let mut next_path = None;
            let mut move_action = None;
            
            // ID для хранения пути перетаскиваемого файла в памяти egui
            let dnd_id = egui::Id::new("dnd_file_path");
        
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            
                for file in &files {
                    let is_selected = self.state.selected_file == Some(file.path.clone());
                    let item_id = egui::Id::new(&file.path);
                
                    // Слушаем клики и перетаскивания
                    let (rect, response) = ui.allocate_at_least(egui::vec2(item_width, item_height), egui::Sense::click_and_drag());
                
                    // --- 1. НАЧАЛО ПЕРЕНОСА (Drag) ---
                    if response.drag_started() {
                        // Сохраняем путь в глобальное хранилище данных egui
                        ui.ctx().data_mut(|d| d.insert_temp(dnd_id, file.path.clone()));
                    }
                
                    // --- 2. ПРИЕМ ФАЙЛА (Drop) ---
                    // Проверяем, есть ли что-то в "кармане" данных
                    let dragged_path: Option<std::path::PathBuf> = ui.ctx().data(|d| d.get_temp(dnd_id));
                    let is_drop_target = file.is_dir && response.hovered() && dragged_path.is_some();
                
                    if is_drop_target && ui.input(|i| i.pointer.any_released()) {
                        if let Some(from_path) = dragged_path {
                            if from_path != file.path {
                                move_action = Some((from_path, file.path.clone()));
                            }
                        }
                        // Очищаем карман после броска
                        ui.ctx().data_mut(|d| d.remove::<std::path::PathBuf>(dnd_id));
                    }
                
                    // --- 3. ВИЗУАЛ ---
                    let is_being_dragged = ui.ctx().is_being_dragged(item_id);
                    let bg_color = if is_drop_target {
                        egui::Color32::from_rgba_unmultiplied(0, 255, 0, 30) // Зеленый "ховер" на папку
                    } else if is_selected || is_being_dragged {
                        egui::Color32::from_rgba_unmultiplied(61, 174, 233, 50)
                    } else if response.hovered() {
                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 10)
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                
                    ui.painter().rect_filled(rect, 4.0, bg_color);
                    if is_selected {
                        ui.painter().rect_stroke(rect, 4.0, (1.0, egui::Color32::from_rgb(61, 174, 233)));
                    }
                
                    // --- 4. ОТРИСОВКА ИКОНОК ---
                    let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    content_ui.vertical_centered(|ui| {
                        ui.add_space(10.0);
                        let icon_size = egui::vec2(64.0, 64.0);
                        let (icon_rect, _) = ui.allocate_exact_size(icon_size, egui::Sense::hover());
                        
                        if let Some(tex) = self.thumb_cache.get_or_load(ui.ctx(), &file.path) {
                            ui.put(icon_rect, egui::Image::new(&tex).fit_to_exact_size(icon_size));
                        } else if file.is_dir {
                            // Тот самый метод отрисовки желтой папки
                            self.paint_custom_folder(ui, icon_rect);
                        } else {
                            ui.put(icon_rect, egui::Label::new(egui::RichText::new("📄").size(48.0)));
                        }
                    
                        ui.add_space(8.0);
                        ui.allocate_ui(egui::vec2(item_width - 10.0, 35.0), |ui| {
                            ui.centered_and_justified(|ui| {
                                ui.add(egui::Label::new(egui::RichText::new(&file.name).size(11.0)).truncate().wrap());
                            });
                        });
                    });
                
                    // --- 5. ФАНТОМ ПРИ ПЕРЕНОСЕ ---
                    if is_being_dragged {
                        if let Some(pointer_pos) = ui.ctx().pointer_interact_pos() {
                            let painter = ui.ctx().debug_painter();
                            painter.text(pointer_pos + egui::vec2(15.0, 15.0), egui::Align2::LEFT_TOP, format!("📁 {}", file.name), egui::FontId::proportional(14.0), egui::Color32::WHITE);
                        }
                    }
                
                    if response.clicked() { self.state.selected_file = Some(file.path.clone()); }
                    if response.double_clicked() {
                        if file.is_dir { next_path = Some(file.path.clone()); } 
                        else { let _ = opener::open(&file.path); }
                    }
                
                    response.context_menu(|ui| {
                        if ui.button("🗑 В корзину").clicked() {
                            let _ = trash::delete(&file.path);
                            ui.close_menu();
                        }
                    });
                }
            });
        
            // 6. ПЕРЕМЕЩЕНИЕ ФАЙЛА
            if let Some((from, to_dir)) = move_action {
                let mut dest = to_dir;
                if let Some(fname) = from.file_name() {
                    dest.push(fname);
                    if let Ok(_) = std::fs::rename(&from, &dest) {
                        let current = self.state.current_path.clone();
                        self.state.navigate_to(current);
                    }
                }
            }
        
            if let Some(path) = next_path {
                self.state.navigate_to(path);
            }
        });
    }




// конец

}

impl eframe::App for FileExplorerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.thumb_cache.cleanup();

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.style_mut().spacing.item_spacing = egui::vec2(8.0, 0.0);
            ui.painter().rect_filled(ui.available_rect_before_wrap(), 0.0, egui::Color32::from_rgb(42, 46, 50));
            self.ui_toolbar(ui);
        });

        egui::TopBottomPanel::bottom("statusbar").show(ctx, |ui| {
            ui.painter().rect_filled(ui.available_rect_before_wrap(), 0.0, egui::Color32::from_rgb(35, 38, 41));
            self.ui_statusbar(ui);
        });

        egui::SidePanel::left("sidebar").show(ctx, |ui| {
            ui.painter().rect_filled(ui.available_rect_before_wrap(), 0.0, egui::Color32::from_rgb(35, 38, 41));
            self.ui_sidebar(ui);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(err) = &self.state.error_message {
                ui.centered_and_justified(|ui| { ui.colored_label(egui::Color32::RED, err); });
            } else {
                self.ui_grid(ui);
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 700.0])
            .with_title("Rust Explorer"),
        ..Default::default()
    };
    
    eframe::run_native(
        "Rust Explorer",
        options,
        Box::new(|cc| Ok(Box::new(FileExplorerApp::new(cc)))),
    )
}