#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod archive;
mod sky;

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
        let hovering = !busy && ctx.input(|input| !input.raw.hovered_files.is_empty());
        egui::CentralPanel::default().show(ctx, |ui| {
            sky::gradient(ui, ui.max_rect(), Color32::from_rgb(239, 247, 249), sky::PAPER);
            egui::Frame::new().inner_margin(16).show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        egui::Frame::new().fill(Color32::from_rgb(249, 230, 198))
                            .stroke(egui::Stroke::new(1.0, Color32::from_rgb(229, 205, 162)))
                            .corner_radius(13).inner_margin(7).show(ui, |ui| {
                                ui.add(sky::image("bytes://ember.svg", include_bytes!("../assets/ember.svg"), egui::vec2(38.0, 38.0)));
                            });
                        ui.vertical(|ui| {
                            ui.label(RichText::new("ClearZip").size(24.0).strong().color(sky::INK));
                            ui.label(RichText::new(t("Pack with the breeze", "乘着微风打包，稳稳送达")).color(sky::MUTED).size(12.0));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.chinese_available && ui.button(if chinese { "English" } else { "中文" }).clicked() {
                                self.chinese = !chinese;
                            }
                            ui.label(RichText::new(env!("CARGO_PKG_VERSION")).small().color(sky::MUTED));
                        });
                    });
                    ui.add_space(12.0);
                    ui.add_enabled_ui(!busy, |ui| {
                        sky::group(ui, |ui| {
                            ui.horizontal(|ui| {
                                let half = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                                if sky::pill(ui, self.mode == Mode::Compress, t("Pack archive", "打包压缩"), egui::vec2(half, 34.0)) {
                                    self.switch(Mode::Compress);
                                }
                                if sky::pill(ui, self.mode == Mode::Extract, t("Extract archive", "解压展开"), egui::vec2(half, 34.0)) {
                                    self.switch(Mode::Extract);
                                }
                            });
                        });
                        ui.add_space(12.0);
                        egui::Frame::new()
                            .fill(if hovering { Color32::from_rgb(244, 251, 248) } else { sky::CARD })
                            .stroke(egui::Stroke::new(2.0, if hovering { sky::GREEN } else { sky::SAGE }))
                            .corner_radius(16).inner_margin(14).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.vertical_centered(|ui| {
                                    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 42.0),
                                        egui::Layout::left_to_right(egui::Align::Center).with_main_align(egui::Align::Center), |ui| {
                                        ui.add(sky::image("bytes://sprite-a.svg", include_bytes!("../assets/sprite-a.svg"), egui::vec2(40.0, 36.0)));
                                        ui.add(sky::image("bytes://sprite-b.svg", include_bytes!("../assets/sprite-b.svg"), egui::vec2(40.0, 36.0)));
                                    });
                                    ui.label(RichText::new(if self.mode == Mode::Compress {
                                        t("Gently drop files or folders here", "把文件或文件夹轻轻拖到这里")
                                    } else {
                                        t("Drop an archive to unpack", "把压缩包轻轻拖到这里")
                                    }).size(16.0).strong().color(sky::INK));
                                    ui.label(RichText::new(t("ZIP · TAR.GZ · TGZ · Safe path validation", "支持 ZIP · TAR.GZ · TGZ · 安全路径检查")).size(12.0).color(sky::MUTED));
                                    ui.add_space(4.0);
                                    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 34.0),
                                        egui::Layout::left_to_right(egui::Align::Center).with_main_align(egui::Align::Center), |ui| {
                                        if ui.button(if self.mode == Mode::Compress { t("Add files", "添加文件") } else { t("Choose archive", "选择压缩包") }).clicked() {
                                            let dialog = rfd::FileDialog::new();
                                            if self.mode == Mode::Compress {
                                                if let Some(paths) = dialog.pick_files() { self.add(paths); }
                                            } else if let Some(path) = dialog.add_filter("Archives", &["zip", "gz", "tgz"]).pick_file() {
                                                self.add(vec![path]);
                                            }
                                        }
                                        if self.mode == Mode::Compress && ui.button(t("Add folder", "添加文件夹")).clicked() {
                                            if let Some(path) = rfd::FileDialog::new().pick_folder() { self.add(vec![path]); }
                                        }
                                    });
                                });
                                if !self.inputs.is_empty() {
                                    ui.separator();
                                    let mut remove = None;
                                    egui::ScrollArea::vertical().max_height(100.0).id_salt("files").show(ui, |ui| {
                                        for (index, path) in self.inputs.iter().enumerate() {
                                            egui::Frame::new().fill(Color32::from_rgb(247, 244, 234))
                                                .stroke(egui::Stroke::new(1.0, sky::BORDER)).corner_radius(9).inner_margin(6)
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        if ui.small_button("×").on_hover_text(t("Remove", "移除")).clicked() { remove = Some(index); }
                                                        let label = name(path);
                                                        ui.add(egui::Label::new(RichText::new(label).strong()).truncate()).on_hover_text(path.display().to_string());
                                                    });
                                                });
                                        }
                                    });
                                    if let Some(index) = remove {
                                        self.inputs.remove(index);
                                        self.destination = None;
                                        self.status = None;
                                    }
                                }
                            });
                        ui.add_space(10.0);
                        if self.mode == Mode::Compress {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(t("Format", "格式")).strong().color(sky::MUTED));
                                let previous = self.format;
                                sky::group(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for (format, text) in [(Format::Zip, "ZIP"), (Format::TarGz, "TAR.GZ")] {
                                            if sky::pill(ui, self.format == format, text, egui::vec2(46.0, 24.0)) { self.format = format; }
                                        }
                                    });
                                });
                                if previous != self.format { self.destination = None; }
                                ui.label(RichText::new(t("Wind level", "风力等级")).strong().color(sky::MUTED));
                                sky::group(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for (level, text) in [(1, t("Fast", "轻风 · 快")), (6, t("Balanced", "微风 · 均")), (9, t("Maximum", "高空 · 紧"))] {
                                            if sky::pill(ui, self.level == level, text, egui::vec2(47.0, 24.0)) { self.level = level; }
                                        }
                                    });
                                });
                            });
                            ui.add_space(8.0);
                        }
                        egui::Frame::new().fill(sky::CARD).stroke(egui::Stroke::new(1.0, sky::BORDER))
                            .corner_radius(11).inner_margin(9).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(t("Destination", "目的地")).strong().color(sky::MUTED));
                                    if ui.add_enabled(!self.inputs.is_empty(), egui::Button::new(t("Change…", "更改…"))).clicked() {
                                        self.choose_destination();
                                    }
                                    let caption = self.destination.clone().or_else(|| self.suggested_output())
                                        .map(|p| p.display().to_string()).unwrap_or_else(|| t("Select files first", "先选择文件").into());
                                    ui.add(egui::Label::new(RichText::new(&caption).color(sky::MUTED)).truncate()).on_hover_text(caption);
                                });
                            });
                        ui.add_space(12.0);
                        let text = if self.mode == Mode::Compress { t("Light the ember · Create archive", "点亮火光，开始压缩") } else { t("Unpack the archive", "唤起小伙伴，开始解压") };
                        let button = egui::Button::new(RichText::new(text).strong().size(16.0).color(Color32::WHITE))
                            .fill(sky::GREEN).stroke(egui::Stroke::NONE).min_size(egui::vec2(ui.available_width(), 42.0)).corner_radius(12);
                        if ui.add_enabled(!self.inputs.is_empty(), button).clicked() {
                            self.start(ctx);
                        }
                    });
                    ui.add_space(12.0);
                    let (done, total) = self.progress;
                    let finished = matches!(&self.status, Some(Ok(_)));
                    let unknown = busy && total == 0;
                    let fraction = if finished { 1.0 } else if busy && total > 0 { done as f32 / total as f32 } else { 0.0 };
                    let message = if finished {
                        t("The castle has arrived!", "城堡已抵达！操作完成")
                    } else if busy {
                        t("The castle is flying through the clouds…", "城堡正在飞越云海…")
                    } else if matches!(&self.status, Some(Err(_))) {
                        t("Flight interrupted", "飞行中断")
                    } else {
                        t("Ready to take flight", "准备就绪，等待起飞")
                    };
                    let detail = if unknown {
                        format!("{done} {}", t("entries", "项"))
                    } else if busy {
                        format!("{done}/{total} · {}%", (fraction * 100.0) as u32)
                    } else if finished {
                        "100%".into()
                    } else {
                        "0%".into()
                    };
                    sky::progress(ui, fraction, busy, unknown, message, &detail);
                    if let Some(result) = &self.status {
                        match result {
                            Ok(path) => { ui.label(RichText::new(path.display().to_string()).color(sky::INK)); }
                            Err(error) => { ui.label(RichText::new(error).color(Color32::from_rgb(170, 39, 39))); }
                        }
                    }
                });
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
            .with_inner_size([660.0, 680.0])
            .with_min_inner_size([560.0, 580.0]),
        ..Default::default()
    };
    eframe::run_native("ClearZip", options, Box::new(|cc| {
        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = sky::PAPER;
        visuals.override_text_color = Some(sky::INK);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(243, 247, 244);
        visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(243, 247, 244);
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, sky::SAGE);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(227, 239, 233);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(227, 239, 233);
        visuals.widgets.active.bg_fill = Color32::from_rgb(213, 231, 220);
        egui_extras::install_image_loaders(&cc.egui_ctx);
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
