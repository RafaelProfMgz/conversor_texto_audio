use std::{
    env,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    thread,
};

use anyhow::{anyhow, Result};
use eframe::egui::{self, Color32, Context, Layout, RichText, Vec2};

use crate::{
    install::{self, Installed},
    package::Package,
};

const ACCENT: Color32 = Color32::from_rgb(100, 79, 204);
const INK: Color32 = Color32::from_rgb(34, 29, 54);
const MUTED: Color32 = Color32::from_rgb(91, 86, 111);
const SURFACE: Color32 = Color32::from_rgb(246, 245, 251);
const ERROR: Color32 = Color32::from_rgb(163, 39, 65);

pub fn run() -> Result<()> {
    let source = env::current_exe()?;
    let package = Package::open(&source)?;
    let data = install::data_home();
    let id = package.manifest.id;
    let wizard = Wizard {
        source,
        title: package.manifest.name,
        version: package.manifest.version,
        destination: data
            .as_ref()
            .map(|base| base.join(&id).to_string_lossy().into_owned())
            .unwrap_or_default(),
        applications: data.map(|base| base.join("applications")),
        id,
        menu: true,
        page: Page::Welcome,
        error: None,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([630.0, 420.0])
            .with_min_inner_size([510.0, 400.0])
            .with_app_id("rust-installer"),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        &format!("Instalar {}", wizard.title),
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_theme(egui::Theme::Light);
            cc.egui_ctx.style_mut_of(egui::Theme::Light, |style| {
                style.visuals.override_text_color = Some(INK);
                style.spacing.item_spacing = Vec2::new(10.0, 10.0);
                style.spacing.button_padding = Vec2::new(14.0, 7.0);
                style.visuals.selection.bg_fill = ACCENT;
            });
            Ok(Box::new(wizard))
        }),
    )
    .map_err(|error| anyhow!("Abrindo o assistente de instalação: {error}"))
}

enum Message {
    Progress(&'static str),
    Finished(Result<Installed>),
}

enum Page {
    Welcome,
    Options,
    Installing {
        rx: Receiver<Message>,
        status: &'static str,
    },
    Done(Installed),
}

struct Wizard {
    source: PathBuf,
    title: String,
    version: String,
    id: String,
    destination: String,
    applications: Option<PathBuf>,
    menu: bool,
    page: Page,
    error: Option<String>,
}

impl Wizard {
    fn start(&mut self, ctx: &Context) {
        let destination = PathBuf::from(&self.destination);
        let source = self.source.clone();
        let applications = self.applications.clone().filter(|_| self.menu);
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = Package::open(&source).and_then(|package| {
                install::install(package, &destination, applications.as_deref(), |note| {
                    let _ = tx.send(Message::Progress(note));
                    ctx.request_repaint();
                })
            });
            let _ = tx.send(Message::Finished(result));
            ctx.request_repaint();
        });
        self.error = None;
        self.page = Page::Installing {
            rx,
            status: "Preparando os arquivos…",
        };
    }

    fn poll(&mut self) {
        let Page::Installing { rx, status } = &mut self.page else {
            return;
        };
        loop {
            let result = match rx.try_recv() {
                Ok(Message::Progress(note)) => {
                    *status = note;
                    continue;
                }
                Ok(Message::Finished(result)) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(anyhow!("A instalação foi interrompida."))
                }
            };
            self.page = match result {
                Ok(installed) => Page::Done(installed),
                Err(error) => {
                    self.error = Some(format!("{error:#}"));
                    Page::Options
                }
            };
            return;
        }
    }
}

impl eframe::App for Wizard {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.poll();
        let ctx = ui.ctx().clone();
        ui.painter().rect_filled(ui.max_rect(), 0.0, SURFACE);
        if matches!(self.page, Page::Installing { .. })
            && ctx.input(|input| input.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }

        egui::Frame::new()
            .fill(Color32::WHITE)
            .inner_margin(egui::Margin::same(26))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!("{}  ·  {}", self.title, self.version))
                        .size(15.0)
                        .color(ACCENT)
                        .strong(),
                );
                let title = match self.page {
                    Page::Welcome => format!("Instalar {}", self.title),
                    Page::Options => "Escolha onde instalar".into(),
                    Page::Installing { .. } => "Instalando o programa".into(),
                    Page::Done(_) => "Instalação concluída".into(),
                };
                ui.label(RichText::new(title).size(28.0).strong());
            });

        egui::Panel::bottom("actions").show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(20, 10))
                .show(ui, |ui| {
                    ui.with_layout(
                        Layout::right_to_left(egui::Align::Center),
                        |ui| match &self.page {
                            Page::Welcome => {
                                if primary(ui, "Avançar").clicked() {
                                    self.page = Page::Options;
                                }
                                close(ui, "Cancelar");
                            }
                            Page::Options => {
                                if ui
                                    .add_enabled(
                                        !self.destination.trim().is_empty(),
                                        primary_button("Instalar"),
                                    )
                                    .clicked()
                                {
                                    self.start(&ctx);
                                }
                                if ui.button("Voltar").clicked() {
                                    self.error = None;
                                    self.page = Page::Welcome;
                                }
                                close(ui, "Cancelar");
                            }
                            Page::Installing { .. } => {}
                            Page::Done(installed) => {
                                if primary(ui, "Abrir aplicativo").clicked() {
                                    match installed.launch() {
                                        Ok(()) => {
                                            ctx.send_viewport_cmd(egui::ViewportCommand::Close)
                                        }
                                        Err(error) => {
                                            self.error = Some(format!(
                                                "Falha ao abrir o aplicativo: {error}"
                                            ))
                                        }
                                    }
                                }
                                close(ui, "Concluir");
                            }
                        },
                    );
                });
        });

        egui::Frame::new()
            .fill(SURFACE)
            .inner_margin(egui::Margin::same(26))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                egui::ScrollArea::vertical().show(ui, |ui| self.content(ui));
            });
    }
}

impl Wizard {
    fn content(&mut self, ui: &mut egui::Ui) {
        match &self.page {
            Page::Welcome => {
                ui.label(
                    RichText::new("Escolha onde salvar o programa e adicione um atalho ao menu de aplicativos.")
                        .size(17.0)
                        .color(MUTED),
                );
                ui.label(RichText::new("A instalação é feita na sua conta do Linux.").color(MUTED));
            }
            Page::Options => self.installation_options(ui),
            Page::Installing { status, .. } => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(*status);
                });
            }
            Page::Done(installed) => {
                ui.label(format!("{} está pronto para usar.", self.title));
                ui.label(RichText::new(installed.folder.display().to_string()).color(MUTED));
                if let Some(error) = &installed.shortcut_error {
                    ui.label(
                        RichText::new(format!("O atalho não foi criado. {error}")).color(ERROR),
                    );
                }
            }
        }
        if let Some(error) = &self.error {
            ui.label(RichText::new(error).color(ERROR));
        }
    }

    fn installation_options(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Pasta de instalação").strong());
        ui.horizontal(|ui| {
            let field_width = ui.available_width() - 118.0;
            ui.add_sized(
                [field_width, 34.0],
                egui::TextEdit::singleline(&mut self.destination),
            );
            if ui.button("Procurar…").clicked() {
                let dialog =
                    rfd::FileDialog::new().set_title("Escolher onde guardar a pasta do programa");
                if let Some(parent) = dialog.pick_folder() {
                    self.destination = parent.join(&self.id).to_string_lossy().into_owned();
                }
            }
        });
        ui.label(RichText::new(
            "Use Procurar para escolher onde guardar a pasta do programa ou digite o caminho completo.",
        ).color(MUTED));
        ui.add_enabled(
            self.applications.is_some(),
            egui::Checkbox::new(&mut self.menu, "Criar atalho no menu de aplicativos"),
        );
    }
}

fn primary_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(ACCENT)
}

fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(primary_button(text))
}

fn close(ui: &mut egui::Ui, text: &str) {
    if ui.button(text).clicked() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }
}
