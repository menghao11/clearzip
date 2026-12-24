#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod archive;

use archive::Format;
use eframe::egui::{self, Color32, RichText};
use std::{path::{Path, PathBuf}, sync::mpsc, thread};

#[derive(PartialEq, Eq)]
enum Mode { Compress, Extract }

enum Event {
    Progress(usize, usize),
    Finished(Result<PathBuf, String>),
}

struct ClearZip {
    chinese: bool,
    chinese_available: bool,
    mode: Mode,
    inputs: Vec<PathBuf>,
    format: Format,
    level: u32,
    destination: Option<PathBuf>,
    receiver: Option<mpsc::Receiver<Event>>,
    progress: (usize, usize),
    status: Option<Result<PathBuf, String>>,
}

impl Default for ClearZip {
    fn default() -> Self {
        Self {
            chinese: false, chinese_available: false, mode: Mode::Compress, inputs: Vec::new(), format: Format::Zip,
            level: 6, destination: None, receiver: None,
            progress: (0, 0), status: None,
        }
    }
}

impl ClearZip {
    fn add(&mut self, paths: Vec<PathBuf>) {
        if self.mode == Mode::Extract {
            self.inputs = paths.into_iter().take(1).collect();
        } else {
            for path in paths {
                if !self.inputs.contains(&path) {
                    self.inputs.push(path);
                }
            }
        }
        self.destination = None;
        self.status = None;
    }

    fn switch(&mut self, mode: Mode) {
        if self.mode != mode {
            self.mode = mode;
            self.inputs.clear();
            self.destination = None;
            self.status = None;
        }
    }

    fn suggested_output(&self) -> Option<PathBuf> {
        let first = self.inputs.first()?;
        let parent = first.parent()?;
        let filename = first.file_name()?.to_string_lossy();
        if self.mode == Mode::Compress {
            let base = if self.inputs.len() == 1 { filename.as_ref() } else { "Archive" };
            Some(parent.join(format!("{base}.{}", self.format.extension())))
        } else {
            let lower = filename.to_lowercase();
            let suffix = [".tar.gz", ".tgz", ".zip"].into_iter()
                .find(|suffix| lower.ends_with(suffix))?;
            let base = &filename[..filename.len() - suffix.len()];
            Some(available_folder(parent, if base.is_empty() { "Extracted" } else { base }))
        }
    }

    fn choose_destination(&mut self) {
        let Some(suggested) = self.suggested_output() else { return; };
        let mut dialog = rfd::FileDialog::new();
        if let Some(parent) = suggested.parent() {
            dialog = dialog.set_directory(parent);
        }
        if self.mode == Mode::Compress {
            if let Some(path) = dialog
                .set_file_name(suggested.file_name().unwrap_or_default().to_string_lossy().as_ref())
                .add_filter(self.format.extension(), &[self.format.extension()])
                .save_file() { self.destination = Some(path); }
        } else if let Some(parent) = dialog.pick_folder() {
            self.destination = suggested.file_name().map(|name| available_folder(&parent, &name.to_string_lossy()));
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let Some(output) = self.destination.clone().or_else(|| self.suggested_output()) else {
            self.status = Some(Err("Select a supported ZIP or TAR.GZ archive.".into()));
            return;
        };
        let inputs = self.inputs.clone();
        let compress = self.mode == Mode::Compress;
        let format = self.format;
        let level = self.level;
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        self.receiver = Some(receiver);
        self.progress = (0, 0);
        self.status = None;
        thread::spawn(move || {
            let progress = |done, total| {
                let _ = sender.send(Event::Progress(done, total));
                ctx.request_repaint();
            };
            let result = if compress {
                archive::compress(&inputs, &output, format, level, progress)
            } else {
                archive::extract(&inputs[0], &output, progress)
            };
            let _ = sender.send(Event::Finished(result.map(|_| output).map_err(|e| format!("{e:#}"))));
            ctx.request_repaint();
        });
    }

    fn receive(&mut self) {
        let Some(receiver) = &self.receiver else { return; };
        loop {
            match receiver.try_recv() {
                Ok(Event::Progress(done, total)) => self.progress = (done, total),
                Ok(Event::Finished(result)) => {
                    self.status = Some(result);
                    self.receiver = None;
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = Some(Err("The archive operation ended unexpectedly.".into()));
                    self.receiver = None;
                    break;
                }
            }
        }
    }
}

fn available_folder(parent: &Path, base: &str) -> PathBuf {
    let candidate = parent.join(base);
    if !candidate.exists() {
        return candidate;
    }
    for index in 2.. {
        let candidate = parent.join(format!("{base} ({index})"));
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!()
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

impl eframe::App for ClearZip {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.receive();
        let busy = self.receiver.is_some();
        let chinese = self.chinese;
        let t = |en, zh| if chinese { zh } else { en };
        if !busy {
            let dropped = ctx.input(|input| input.raw.dropped_files.clone());
            self.add_dropped(dropped);
        }
        egui::CentralPanel::default().show(ctx, |ui| {
          egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("ClearZip").size(30.0).strong().color(Color32::from_rgb(25, 77, 83)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.chinese_available && ui.small_button(if chinese { "English" } else { "中文" }).clicked() {
                        self.chinese = !chinese;
                    }
                });
            });
            ui.label(RichText::new(t("Compress and extract files", "轻松压缩和解压文件")).color(Color32::from_gray(104)));
            ui.add_space(20.0);
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
                    if ui.selectable_label(self.mode == Mode::Compress, RichText::new(t("Compress", "压缩")).size(17.0)).clicked() {
                        self.switch(Mode::Compress);
                    }
                    if ui.selectable_label(self.mode == Mode::Extract, RichText::new(t("Extract", "解压")).size(17.0)).clicked() {
                        self.switch(Mode::Extract);
                    }
                });
                ui.add_space(12.0);
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .stroke(egui::Stroke::new(1.0, Color32::from_rgb(214, 226, 226)))
                    .corner_radius(12)
                    .inner_margin(18)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.add_space(8.0);
                            ui.label(RichText::new(if self.mode == Mode::Compress { t("Drop files or folders here", "将文件或文件夹拖到这里") } else { t("Drop an archive here", "将压缩包拖到这里") }).size(19.0).strong());
                            ui.label(RichText::new("ZIP · TAR.GZ").weak());
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if ui.button(if self.mode == Mode::Compress { t("Add files", "添加文件") } else { t("Choose archive", "选择压缩包") }).clicked() {
                                    let dialog = rfd::FileDialog::new();
                                    if self.mode == Mode::Compress {
                                        if let Some(paths) = dialog.pick_files() { self.add(paths); }
                                    } else if let Some(path) = dialog.add_filter("Archives", &["zip", "gz", "tgz"]).pick_file() {
                                        self.add(vec![path]);
                                    }
                                }
                                if self.mode == Mode::Compress && ui.button(t("Add folder", "添加文件夹")).clicked() {
                                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                        self.add(vec![path]);
                                    }
                                }
                            });
                        });
                        ui.add_space(14.0);
                        if !self.inputs.is_empty() {
                            ui.separator();
                            let mut remove = None;
                            egui::ScrollArea::vertical().max_height(112.0).show(ui, |ui| {
                                for (index, path) in self.inputs.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.label(name(path)).on_hover_text(path.display().to_string());
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.small_button(t("Remove", "移除")).clicked() { remove = Some(index); }
                                        });
                                    });
                                }
                            });
                            if let Some(index) = remove {
                                self.inputs.remove(index);
                                self.destination = None;
                            }
                        }
                    });
                ui.add_space(16.0);
                if self.mode == Mode::Compress {
                    ui.horizontal(|ui| {
                        ui.label(t("Format", "格式"));
                        let previous = self.format;
                        egui::ComboBox::from_id_salt("format")
                            .selected_text(self.format.extension().to_uppercase())
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.format, Format::Zip, "ZIP");
                                ui.selectable_value(&mut self.format, Format::TarGz, "TAR.GZ");
                            });
                        if previous != self.format { self.destination = None; }
                        ui.add_space(16.0);
                        ui.label(t("Compression", "压缩等级"));
                        egui::ComboBox::from_id_salt("level")
                            .selected_text(match self.level { 1 => t("Fast", "快速"), 9 => t("Maximum", "最大"), _ => t("Balanced", "均衡") })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.level, 1, t("Fast", "快速"));
                                ui.selectable_value(&mut self.level, 6, t("Balanced", "均衡"));
                                ui.selectable_value(&mut self.level, 9, t("Maximum", "最大"));
                            });
                    });
                    ui.add_space(10.0);
                }
                ui.label(RichText::new(t("Destination", "输出位置")).strong());
                ui.horizontal(|ui| {
                    let output = self.destination.clone().or_else(|| self.suggested_output());
                    let caption = output.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| t("Select files to set destination", "先选择文件").into());
                    if ui.add_enabled(!self.inputs.is_empty(), egui::Button::new(t("Browse…", "浏览…"))).clicked() {
                        self.choose_destination();
                    }
                    ui.add(egui::Label::new(RichText::new(&caption).weak()).truncate()).on_hover_text(caption);
                });
                ui.add_space(16.0);
                let text = if self.mode == Mode::Compress { t("Create archive", "开始压缩") } else { t("Extract archive", "开始解压") };
                let button = egui::Button::new(RichText::new(text).size(16.0).color(Color32::WHITE))
                    .fill(Color32::from_rgb(23, 112, 113))
                    .min_size(egui::vec2(ui.available_width(), 44.0))
                    .corner_radius(8);
                if ui.add_enabled(!self.inputs.is_empty(), button).clicked() {
                    self.start(ctx);
                }
            });
            ui.add_space(12.0);
            if busy {
                let (done, total) = self.progress;
                if total > 0 {
                    ui.add(egui::ProgressBar::new(done as f32 / total as f32).text(format!("{done} / {total} {}", t("entries", "项"))));
                } else {
                    ui.horizontal(|ui| { ui.spinner(); ui.label(format!("{} {done} {}", t("Working…", "正在处理…"), t("entries", "项"))); });
                }
            }
            if let Some(result) = &self.status {
                match result {
                    Ok(path) => {
                        ui.label(RichText::new(t("Completed successfully", "操作完成")).strong().color(Color32::from_rgb(20, 120, 77)));
                        ui.label(path.display().to_string());
                    }
                    Err(error) => { ui.label(RichText::new(error).color(Color32::from_rgb(170, 39, 39))); }
                }
            }
          });
        });
    }
}

impl ClearZip {
    fn add_dropped(&mut self, dropped: Vec<egui::DroppedFile>) {
        let paths: Vec<_> = dropped.into_iter().filter_map(|item| item.path).collect();
        if !paths.is_empty() {
            self.destination = None;
            self.add(paths);
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([620.0, 560.0])
            .with_min_inner_size([560.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native("ClearZip", options, Box::new(|cc| {
        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = Color32::from_rgb(246, 249, 248);
        visuals.selection.bg_fill = Color32::from_rgb(207, 235, 231);
        cc.egui_ctx.set_visuals(visuals);
        cc.egui_ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(12.0, 7.0);
        });
        let mut app = ClearZip::default();
        let candidates = [
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "C:/Windows/Fonts/msyh.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        ];
        if let Some(data) = candidates.iter().find_map(|path| std::fs::read(path).ok()) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert("cjk".into(), egui::FontData::from_owned(data).into());
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push("cjk".into());
            }
            cc.egui_ctx.set_fonts(fonts);
            app.chinese = true;
            app.chinese_available = true;
        }
        Ok(Box::new(app))
    }))
}
