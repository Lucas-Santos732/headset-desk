use crate::{
    audio,
    monitor::{Action, Backend},
};
use eframe::egui::{self, Color32, RichText};
use std::sync::mpsc::{self, Receiver};

struct HeadsetApp {
    report: String,
    show_details: bool,
    show_about: bool,
    pending: Option<Receiver<Result<String, String>>>,
    connected: bool,
    error: bool,
    audio: Option<audio::State>,
    audio_pending: Option<Receiver<Result<audio::State, String>>>,
    audio_message: String,
    audio_error: bool,
    backend: Backend,
    service_active: bool,
    battery: Option<crate::battery::Report>,
    battery_monitor: crate::battery::Monitor,
    slider: f32,
    mic_slider: f32,
    mic_dragging: bool,
    headset: egui::TextureHandle,
    dragging: bool,
    action_label: Option<&'static str>,
    queued: Option<Action>,
}

impl HeadsetApp {
    fn audio_action(&mut self, _ctx: &egui::Context, action: Action) {
        if self.audio_pending.is_some() {
            if !matches!(action, Action::Poll) {
                self.queued = Some(action);
            }
            return;
        }
        self.action_label = match action {
            Action::Poll => None,
            Action::Enable => Some("Correção ativada. Mixer PCM mantido em 100%."),
            Action::Volume(_) => Some("Volume atualizado."),
            Action::Mute(_) => Some("Mudo atualizado."),
            Action::MicrophoneVolume(_) => Some("Volume do microfone atualizado."),
            Action::MicrophoneMute(_) => Some("Mudo do microfone atualizado."),
            Action::KeepAwake(_) => Some("Preferência de manter acordado atualizada."),
        };
        let (sender, receiver) = mpsc::channel();
        self.audio_pending = Some(receiver);
        self.backend.request(action, sender);
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        self.battery_monitor.refresh();
        if self.pending.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        self.pending = Some(receiver);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(crate::diagnose().map_err(|error| error.to_string()));
            ctx.request_repaint();
        });
    }
}

impl eframe::App for HeadsetApp {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(receiver) = &self.pending {
            match receiver.try_recv() {
                Ok(result) => {
                    self.pending = None;
                    self.error = result.is_err();
                    self.report = result.unwrap_or_else(|error| format!("Falha ao detectar o headset: {error}\nVerifique as permissões de acesso aos dispositivos USB."));
                    self.connected = !self.error && self.report.starts_with("Dongle:");
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.error = true;
                    self.connected = false;
                    self.report = "Diagnóstico interrompido. Clique em Atualizar diagnóstico para tentar novamente.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(receiver) = &self.audio_pending {
            match receiver.try_recv() {
                Ok(result) => {
                    self.audio_pending = None;

                    match result {
                        Ok(state) => {
                            if !self.dragging && self.queued.is_none() {
                                self.slider = state.volume;
                            }
                            if !self.mic_dragging && self.queued.is_none() {
                                self.mic_slider =
                                    state.microphone.as_ref().map_or(0.0, |m| m.volume);
                            }
                            self.audio = Some(state);
                            if self.audio_error {
                                self.audio_message.clear();
                                self.audio_error = false;
                            }
                            if let Some(message) = self.action_label.take() {
                                self.audio_message = message.into();
                                self.audio_error = false;
                            }
                        }
                        Err(error) => {
                            self.audio = None;
                            self.audio_message = error;
                            self.audio_error = true;
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.audio_pending = None;
                    self.audio = None;
                    self.audio_error = true;
                    self.audio_message =
                        "Operação de áudio interrompida. Atualize o diagnóstico.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.audio_pending.is_none() {
            if let Some(action) = self.queued.take() {
                self.audio_action(ctx, action);
            }
        }
        while let Ok(event) = self.backend.events.try_recv() {
            if self.audio_pending.is_some() {
                continue;
            }
            match event {
                Ok(state) => {
                    if !self.dragging && self.queued.is_none() {
                        self.slider = state.volume;
                    }
                    self.connected = true;
                    if !self.mic_dragging && self.queued.is_none() {
                        self.mic_slider = state.microphone.as_ref().map_or(0.0, |m| m.volume);
                    }
                    self.audio = Some(state);
                    if self.audio_error {
                        self.audio_message.clear();
                        self.audio_error = false;
                    }
                }
                Err(error) => {
                    self.audio = None;
                    self.audio_message = error;
                    self.audio_error = true;
                }
            }
        }
        if ctx.input(|input| input.key_pressed(egui::Key::F1)) {
            self.show_about = true;
        }
        while let Ok(report) = self.battery_monitor.events.try_recv() {
            self.battery = Some(report);
        }
        let ready = self.audio.as_ref().is_some_and(|s| s.software);
        let busy = self.audio_pending.is_some() && self.action_label.is_some();
        egui::TopBottomPanel::bottom("connection_footer")
            .exact_height(108.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(24, 12)),
            )
            .show(ctx, |ui| {
                ui.separator();
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if self.audio.is_none() {
                            "AGUARDANDO HEADSET"
                        } else if ready {
                            "PROTEÇÃO ESTÉREO ATIVA"
                        } else {
                            "PROTEÇÃO ESTÉREO DESATIVADA"
                        })
                        .size(10.0)
                        .color(MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !ready
                            && ui
                                .add_enabled(
                                    !busy && self.audio.is_some(),
                                    egui::Button::new("Ativar correção"),
                                )
                                .clicked()
                        {
                            self.audio_action(ctx, Action::Enable);
                        }
                        if ui
                            .add_enabled(self.pending.is_none(), egui::Button::new("Atualizar"))
                            .clicked()
                        {
                            self.refresh(ctx);
                            self.audio_action(ctx, Action::Poll);
                        }
                        if ui
                            .button("Sobre")
                            .on_hover_text("Sobre o aplicativo (F1)")
                            .clicked()
                        {
                            self.show_about = true;
                        }
                        if ui.button("Detalhes da conexão").clicked() {
                            self.show_details = true;
                        }
                    });
                });
                let message = if busy {
                    "Aplicando alteração…"
                } else if !self.audio_message.is_empty() {
                    &self.audio_message
                } else if ready {
                    "PCM 100% nos dois canais · volume por software"
                } else {
                    "Conecte o dongle USB para acessar os controles."
                };
                ui.add(egui::Label::new(RichText::new(message).size(11.0).color(MUTED)).truncate())
                    .on_hover_text(message);
                ui.label(
                    RichText::new(if self.service_active {
                        "Proteção em segundo plano ativa, inclusive com a janela fechada."
                    } else {
                        "Proteção por eventos ativa nesta janela."
                    })
                    .size(10.0)
                    .color(DIM),
                );
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(24.0))
            .show(ctx, |ui| {

                    let ready = self.audio.as_ref().is_some_and(|s| s.software);
                    let busy = self.audio_pending.is_some() && self.action_label.is_some();
                    let microphone = self.audio.as_ref().and_then(|s| s.microphone.clone());
                    let mic_ready = microphone.is_some();
                    ui.horizontal(|ui| {
                        ui.label(display("HEADSET DESK", 12.0).color(MUTED));
                        ui.label(RichText::new("/  DEVICE CONTROL").size(10.0).color(DIM));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (dot, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                            ui.painter().circle_filled(dot.center(), 2.5, if self.connected { TEXT } else { DIM });
                            ui.label(RichText::new(if self.connected { "Dongle conectado" } else { "Dongle desconectado" }).size(11.0).color(MUTED));
                        });
                    });
                    ui.add_space(10.0);
                    ui.label(display(crate::identity::NAME, 36.0));
                    ui.label(RichText::new(crate::identity::COMPATIBILITY).size(11.0).color(MUTED));
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("SEM FIO").size(10.0).color(MUTED));
                        ui.label(RichText::new("/  2,4 GHz  /  ESTÉREO").size(10.0).color(DIM));
                    });
                    ui.add_space(16.0);
                    let gap = 18.0;
                    let side = ((ui.available_width() - 2.0 * gap) * 0.27).max(205.0);
                    let middle = (ui.available_width() - 2.0 * side - 2.0 * gap).max(260.0);
                    let mut volume_rect = egui::Rect::NOTHING;
                    let mut mute_rect = egui::Rect::NOTHING;
                    let mut mic_rect = egui::Rect::NOTHING;
                    let mut info_rect = egui::Rect::NOTHING;
                    let mut illustration_rect = egui::Rect::NOTHING;
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(egui::vec2(side, 408.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(side);
                            volume_rect = card().show(ui, |ui| {
                                ui.set_width((side - 40.0).max(160.0));
                                ui.set_min_height(149.0);
                                let response = level_control(ui, "Volume", &mut self.slider, self.audio.is_some(), ready && !busy);
                                self.dragging = response.dragged();
                                if response.drag_stopped() || (response.changed() && !response.dragged()) {
                                    self.audio_action(ctx, Action::Volume(self.slider));
                                }
                                ui.label(RichText::new("Saída do headset").size(11.0).color(DIM));
                            }).response.rect;
                            ui.add_space(14.0);
                            mute_rect = card().show(ui, |ui| {
                                ui.set_width((side - 40.0).max(160.0));
                                ui.set_min_height(151.0);
                                ui.label(display("Mudo", 15.0));
                                ui.add_space(14.0);
                                let mut muted = self.audio.as_ref().is_some_and(|s| s.muted);
                                if switch(ui, "Silenciar fone", &mut muted, ready && !busy) { self.audio_action(ctx, Action::Mute(muted)); }
                                let mut mic_muted = microphone.as_ref().is_some_and(|m| m.muted);
                                if switch(ui, "Silenciar microfone", &mut mic_muted, mic_ready && !busy) { self.audio_action(ctx, Action::MicrophoneMute(mic_muted)); }
                                ui.add_space(6.0);
                                ui.label(RichText::new("Controles independentes").size(10.0).color(DIM));
                            }).response.rect;
                        });
                        ui.allocate_ui_with_layout(egui::vec2(middle, 408.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                            ui.set_width(middle);
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(middle, 358.0), egui::Sense::hover());
                            illustration_rect = rect;
                            let painter = ui.painter_at(rect);
                            painter.circle_filled(rect.center(), (middle * 0.46).min(165.0), Color32::from_gray(18));
                            painter.circle_stroke(rect.center(), (middle * 0.46).min(165.0), egui::Stroke::new(1.0, LINE));
                            let image_size = egui::vec2((middle + 12.0).min(388.0), (middle + 12.0).min(388.0));
                            let image_rect = egui::Rect::from_center_size(rect.center(), image_size);
                            painter.image(self.headset.id(), image_rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                            ui.label(display("ILUSTRAÇÃO GENÉRICA", 11.0));
                            ui.label(RichText::new("VISUAL PRÓPRIO DO HEADSET DESK").size(9.0).color(DIM));
                        });
                        ui.allocate_ui_with_layout(egui::vec2(side, 408.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(side);
                            mic_rect = card().show(ui, |ui| {
                                ui.set_width((side - 40.0).max(160.0));
                                ui.set_min_height(149.0);
                                let response = level_control(ui, "Microfone", &mut self.mic_slider, mic_ready, mic_ready && !busy);
                                self.mic_dragging = response.dragged();
                                if response.drag_stopped() || (response.changed() && !response.dragged()) {
                                    self.audio_action(ctx, Action::MicrophoneVolume(self.mic_slider));
                                }
                                ui.label(RichText::new(if mic_ready { "Nível de entrada" } else { "Entrada indisponível" }).size(11.0).color(DIM));
                            }).response.rect;
                            ui.add_space(14.0);
                            info_rect = card().show(ui, |ui| {
                                ui.set_width((side - 40.0).max(160.0));
                                ui.set_min_height(151.0);
                                ui.label(display("Dispositivo", 15.0));
                                ui.add_space(12.0);
                                let (battery, source) = match &self.battery {
                                    Some(crate::battery::Report::Level { percent, source }) => (format!("{percent:.0}%"), *source),
                                    Some(crate::battery::Report::Error(_)) => ("Indisponível".into(), "Sem acesso à leitura"),
                                    Some(crate::battery::Report::Unavailable(_)) => ("Não informada".into(), if self.connected { "Sem leitura pelo dongle USB" } else { "Sem dados de bateria" }),
                                    None => ("Verificando".into(), "Consultando o sistema"),
                                };
                                info_row(ui, "Bateria", &battery);
                                ui.label(RichText::new(source).size(9.0).color(DIM));
                                ui.add_space(9.0);
                                info_row(ui, "Conexão", if self.connected { "USB 2,4 GHz" } else { "Desconectado" });
                                info_row(ui, "Áudio", "Estéreo");
                                info_row(ui, "USB ID", "040b:0897");
                            }).response.rect;
                        });
                    });
                    // Subtle callouts follow the four groups in the supplied layout sketch.
                    let photo = illustration_rect;
                    callout(ui.painter(), volume_rect.right_center(), egui::pos2(photo.left() + photo.width() * 0.28, photo.top() + photo.height() * 0.45));
                    callout(ui.painter(), mute_rect.right_center(), egui::pos2(photo.left() + photo.width() * 0.31, photo.top() + photo.height() * 0.76));
                    callout(ui.painter(), mic_rect.left_center(), egui::pos2(photo.right() - photo.width() * 0.25, photo.top() + photo.height() * 0.28));
                    callout(ui.painter(), info_rect.left_center(), egui::pos2(photo.right() - photo.width() * 0.24, photo.top() + photo.height() * 0.72));
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        let mut awake = self.audio.as_ref().is_some_and(|s| s.keep_awake);
                        ui.allocate_ui_with_layout(egui::vec2(220.0, 34.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            if switch(ui, "Manter acordado", &mut awake, ready && !busy) { self.audio_action(ctx, Action::KeepAwake(awake)); }
                        });
                        ui.label(RichText::new("EXPERIMENTAL").size(9.0).color(DIM));
                        if awake { ui.label(RichText::new(if self.audio.as_ref().is_some_and(|s| s.keep_awake_active) { "Fluxo silencioso ativo" } else { "Aguardando fluxo" }).size(11.0).color(MUTED)); }
                    });
                    ui.label(RichText::new("Envia silêncio ao headset. Pode aumentar o consumo de bateria; o firmware pode ignorar o sinal.").size(10.0).color(DIM));
            });
        if self.show_details {
            egui::Window::new("Detalhes da conexão")
                .open(&mut self.show_details)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .default_width(640.0)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&self.report)
                                .monospace()
                                .size(12.0)
                                .color(TEXT),
                        )
                        .wrap()
                        .selectable(true),
                    );
                    if let Some(
                        crate::battery::Report::Unavailable(message)
                        | crate::battery::Report::Error(message),
                    ) = &self.battery
                    {
                        ui.add_space(12.0);
                        ui.label(RichText::new(message).size(12.0).color(MUTED));
                    }
                    if !self.audio_message.is_empty() {
                        ui.add_space(12.0);
                        ui.label(RichText::new(&self.audio_message).size(12.0).color(MUTED));
                    }
                    ui.add_space(10.0);
                });
        }
        if self.show_about {
            egui::Window::new("Sobre o Headset Desk")
                .open(&mut self.show_about)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .default_width(650.0)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(display(crate::identity::NAME, 24.0));
                    ui.label(RichText::new(format!("Versão {} · Código sob licença MIT", env!("CARGO_PKG_VERSION"))).color(MUTED));
                    ui.label(crate::identity::COMPATIBILITY);
                    ui.add_space(14.0);
                    ui.label(crate::identity::LEGAL_NOTICE);
                    ui.add_space(8.0);
                    ui.label(crate::identity::NO_AFFILIATION);
                    ui.separator();
                    ui.label(RichText::new(crate::identity::ARTWORK_NOTICE).size(11.0).color(MUTED));
                    ui.label(RichText::new("Ícone original do projeto. Fonte Russo One sob SIL Open Font License; veja THIRD_PARTY_NOTICES.md.").size(11.0).color(MUTED));
                });
        }
    }
}

pub fn run() -> eframe::Result {
    let icon = image::load_from_memory(include_bytes!("../assets/icons/headset-desk-256.png"))
        .expect("Ícone incorporado")
        .to_rgba8();
    let icon = egui::IconData {
        width: icon.width(),
        height: icon.height(),
        rgba: icon.into_raw(),
    };
    eframe::run_native(
        crate::identity::WINDOW_TITLE,
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(icon)
                .with_app_id("headset-desk")
                .with_inner_size([1128.0, 836.0])
                .with_min_inner_size([1128.0, 836.0])
                .with_max_inner_size([1128.0, 836.0])
                .with_resizable(false)
                .with_maximize_button(false),
            ..Default::default()
        },
        Box::new(|cc| {
            configure_style(&cc.egui_ctx);
            let mut app = HeadsetApp {
                report: "Procurando o dongle USB…".into(),
                show_details: false,
                show_about: false,
                pending: None,
                connected: false,
                error: false,
                audio: None,
                audio_pending: None,
                audio_message: String::new(),
                audio_error: false,
                service_active: crate::service::active(),
                battery: None,
                battery_monitor: crate::battery::Monitor::start(cc.egui_ctx.clone()),
                backend: Backend::start(Some(cc.egui_ctx.clone())),
                slider: 0.0,
                mic_slider: 0.0,
                mic_dragging: false,
                headset: {
                    let pixels = image::load_from_memory(include_bytes!(
                        "../assets/headset-illustration.png"
                    ))
                    .expect("Ilustração genérica incorporada")
                    .to_rgba8();
                    let size = [pixels.width() as usize, pixels.height() as usize];
                    cc.egui_ctx.load_texture(
                        "Ilustração genérica de headset",
                        egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_raw()),
                        egui::TextureOptions::LINEAR,
                    )
                },
                dragging: false,
                action_label: None,
                queued: None,
            };
            app.refresh(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

const BG: Color32 = Color32::from_gray(10);
const PANEL: Color32 = Color32::from_gray(18);
const LINE: Color32 = Color32::from_gray(38);
const TEXT: Color32 = Color32::from_gray(237);
const MUTED: Color32 = Color32::from_gray(155);
const DIM: Color32 = Color32::from_gray(110);
fn display(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text)
        .font(egui::FontId::new(
            size,
            egui::FontFamily::Name("display".into()),
        ))
        .color(TEXT)
}
fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(8)
        .stroke(egui::Stroke::new(1.0, LINE))
        .inner_margin(20.0)
}
fn level_control(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut f32,
    available: bool,
    enabled: bool,
) -> egui::Response {
    ui.label(display(name, 16.0));
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.label(display(
            if available {
                format!("{value:.0}")
            } else {
                "—".into()
            },
            34.0,
        ));
        if available {
            ui.label(RichText::new("%").size(15.0).color(MUTED));
        }
    });
    ui.add_space(12.0);
    ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(80.0);
    let response = ui.add_enabled(
        enabled,
        egui::Slider::new(value, 0.0..=100.0)
            .integer()
            .show_value(false)
            .trailing_fill(true),
    );
    ui.add_space(5.0);
    response
}
fn switch(ui: &mut egui::Ui, caption: &str, value: &mut bool, enabled: bool) -> bool {
    let (rect, mut response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 31.0),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *value, caption)
    });
    let changed = enabled && response.clicked();
    if changed {
        *value = !*value;
        response.mark_changed();
    }
    let color = if enabled { TEXT } else { DIM };
    ui.painter().text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        caption,
        egui::FontId::proportional(12.0),
        color,
    );
    let track = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 17.0, rect.center().y),
        egui::vec2(34.0, 18.0),
    );
    ui.painter()
        .rect_filled(track, 9.0, if *value { TEXT } else { LINE });
    let x = if *value {
        track.right() - 9.0
    } else {
        track.left() + 9.0
    };
    ui.painter().circle_filled(
        egui::pos2(x, track.center().y),
        6.0,
        if *value { BG } else { MUTED },
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            3.0,
            egui::Stroke::new(1.0, TEXT),
            egui::StrokeKind::Outside,
        );
    }
    changed
}
fn info_row(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).size(11.0).color(MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).size(11.0).color(TEXT));
        });
    });
}
fn callout(painter: &egui::Painter, start: egui::Pos2, end: egui::Pos2) {
    if !start.is_finite() || !end.is_finite() {
        return;
    }
    let direction = (end.x - start.x).signum();
    let a = start + egui::vec2(direction * 24.0, 0.0);
    let b = end - egui::vec2(direction * 34.0, 0.0);
    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
        [start, a, b, end],
        false,
        Color32::TRANSPARENT,
        egui::Stroke::new(1.0, Color32::from_gray(70)),
    ));
    painter.circle_filled(end, 2.5, TEXT);
    painter.circle_stroke(end, 5.5, egui::Stroke::new(1.0, Color32::from_gray(60)));
}
fn configure_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Russo One".into(),
        egui::FontData::from_static(include_bytes!("../assets/RussoOne-Regular.ttf")).into(),
    );
    fonts.families.insert(
        egui::FontFamily::Name("display".into()),
        vec!["Russo One".into()],
    );
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.panel_fill = BG;
    style.visuals.extreme_bg_color = BG;
    style.visuals.faint_bg_color = PANEL;
    style.visuals.selection.bg_fill = TEXT;
    style.visuals.selection.stroke = egui::Stroke::new(1.0, BG);
    style.visuals.widgets.inactive.bg_fill = Color32::from_gray(48);
    style.visuals.widgets.inactive.weak_bg_fill = Color32::from_gray(25);
    style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT);
    style.visuals.widgets.hovered.bg_fill = Color32::from_gray(95);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_gray(45);
    style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, MUTED);
    style.visuals.widgets.active.bg_fill = TEXT;
    style.visuals.widgets.active.weak_bg_fill = Color32::from_gray(70);
    style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.5, TEXT);
    style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, LINE);
    style.spacing.item_spacing = egui::vec2(9.0, 7.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(11.0));
    ctx.set_style(style);
}
