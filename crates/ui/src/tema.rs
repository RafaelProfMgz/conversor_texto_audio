//! Paleta "Abajur" (docs/identidade-visual.md) aplicada ao egui.

use egui::{
    Color32, Context, CornerRadius, FontId, Shadow, Stroke, TextStyle, Theme, ThemePreference, Ui,
    Visuals,
};
use narrar_nucleo::caminhos::Tema;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paleta {
    pub escuro: bool,
    pub fundo: Color32,
    pub superficie: Color32,
    pub superficie_2: Color32,
    pub linha: Color32,
    pub texto: Color32,
    pub texto_suave: Color32,
    pub texto_fraco: Color32,
    pub acento: Color32,
    pub sobre_acento: Color32,
    pub sucesso: Color32,
    pub erro: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Paleta {
    pub const ESCURO: Paleta = Paleta {
        escuro: true,
        fundo: rgb(0x16, 0x13, 0x0F),
        superficie: rgb(0x20, 0x1C, 0x17),
        superficie_2: rgb(0x2A, 0x25, 0x1E),
        linha: rgb(0x3A, 0x33, 0x2A),
        texto: rgb(0xF2, 0xEA, 0xDF),
        texto_suave: rgb(0xB8, 0xAC, 0x9C),
        texto_fraco: rgb(0x8F, 0x83, 0x73),
        acento: rgb(0xE0, 0xA4, 0x58),
        sobre_acento: rgb(0x1A, 0x14, 0x0C),
        sucesso: rgb(0x8F, 0xBF, 0x7A),
        erro: rgb(0xE8, 0x83, 0x6A),
    };

    pub const CLARO: Paleta = Paleta {
        escuro: false,
        fundo: rgb(0xFA, 0xF6, 0xEF),
        superficie: rgb(0xFF, 0xFF, 0xFF),
        superficie_2: rgb(0xF2, 0xEC, 0xE2),
        linha: rgb(0xE3, 0xD9, 0xCA),
        texto: rgb(0x2A, 0x23, 0x1B),
        texto_suave: rgb(0x5E, 0x52, 0x46),
        texto_fraco: rgb(0x75, 0x68, 0x5A),
        acento: rgb(0x9A, 0x5A, 0x16),
        sobre_acento: rgb(0xFF, 0xFF, 0xFF),
        sucesso: rgb(0x3F, 0x6B, 0x2E),
        erro: rgb(0xA6, 0x3F, 0x27),
    };

    pub fn de(theme: Theme) -> Self {
        match theme {
            Theme::Dark => Self::ESCURO,
            Theme::Light => Self::CLARO,
        }
    }

    pub fn acento_suave(&self) -> Color32 {
        mistura(
            self.superficie,
            self.acento,
            if self.escuro { 0.16 } else { 0.10 },
        )
    }

    pub fn acento_forte(&self) -> Color32 {
        if self.escuro {
            mistura(self.acento, Color32::WHITE, 0.14)
        } else {
            mistura(self.acento, Color32::BLACK, 0.14)
        }
    }

    pub fn acento_pressionado(&self) -> Color32 {
        if self.escuro {
            mistura(self.acento, Color32::BLACK, 0.12)
        } else {
            mistura(self.acento, Color32::BLACK, 0.28)
        }
    }
}

pub fn mistura(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

pub fn paleta(ui: &Ui) -> Paleta {
    Paleta::de(ui.ctx().theme())
}

pub const ESCALA_MIN: f32 = 0.9;
pub const ESCALA_MAX: f32 = 1.6;

pub fn aplicar(ctx: &Context, tema: Tema, escala: f32) {
    let preferencia = match tema {
        Tema::Sistema => ThemePreference::System,
        Tema::Escuro => ThemePreference::Dark,
        Tema::Claro => ThemePreference::Light,
    };
    ctx.set_theme(preferencia);
    ctx.set_visuals_of(Theme::Dark, visuais(&Paleta::ESCURO));
    ctx.set_visuals_of(Theme::Light, visuais(&Paleta::CLARO));
    ctx.all_styles_mut(estilo);
    ctx.options_mut(|o| o.input_options.zoom_modifier = egui::Modifiers::NONE);
    let escala = escala.clamp(ESCALA_MIN, ESCALA_MAX);
    if (ctx.zoom_factor() - escala).abs() > f32::EPSILON {
        ctx.set_zoom_factor(escala);
    }
}

fn estilo(s: &mut egui::Style) {
    use egui::FontFamily::{Monospace, Proportional};
    s.text_styles = [
        (TextStyle::Heading, FontId::new(22.0, Proportional)),
        (TextStyle::Body, FontId::new(16.0, Proportional)),
        (TextStyle::Button, FontId::new(16.0, Proportional)),
        (TextStyle::Small, FontId::new(13.0, Proportional)),
        (TextStyle::Monospace, FontId::new(14.0, Monospace)),
    ]
    .into();
    s.spacing.item_spacing = egui::vec2(8.0, 8.0);
    s.spacing.button_padding = egui::vec2(14.0, 8.0);
    s.spacing.interact_size = egui::vec2(40.0, 40.0);
    s.spacing.window_margin = egui::Margin::same(24);
    s.spacing.scroll = egui::style::ScrollStyle::solid();
    s.spacing.scroll.bar_width = 10.0;
    s.spacing.scroll.handle_min_length = 40.0;
    s.interaction.selectable_labels = false;
    s.animation_time = 0.12;
}

fn visuais(p: &Paleta) -> Visuals {
    let mut v = if p.escuro {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = p.fundo;
    v.window_fill = p.superficie;
    v.extreme_bg_color = p.superficie_2;
    v.faint_bg_color = p.superficie_2;
    v.code_bg_color = p.superficie_2;
    v.window_stroke = Stroke::new(1.0, p.linha);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.hyperlink_color = p.acento;
    v.warn_fg_color = p.acento;
    v.error_fg_color = p.erro;
    v.weak_text_color = Some(p.texto_suave);
    v.selection.bg_fill = p.acento_suave();
    v.selection.stroke = Stroke::new(1.0, p.texto);
    v.text_cursor.stroke = Stroke::new(2.0, p.acento);
    let sombra = Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if p.escuro { 140 } else { 50 }),
    };
    v.window_shadow = sombra;
    v.popup_shadow = sombra;

    let raio = CornerRadius::same(8);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.superficie;
    w.noninteractive.weak_bg_fill = p.superficie;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.linha);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.texto);
    w.noninteractive.corner_radius = raio;
    for (e, borda) in [
        (&mut w.inactive, p.linha),
        (&mut w.hovered, p.texto_fraco),
        (&mut w.active, p.acento),
        (&mut w.open, p.linha),
    ] {
        e.bg_fill = p.superficie_2;
        e.weak_bg_fill = p.superficie_2;
        e.bg_stroke = Stroke::new(1.0, borda);
        e.fg_stroke = Stroke::new(1.0, p.texto);
        e.corner_radius = raio;
        e.expansion = 0.0;
    }
    v
}
