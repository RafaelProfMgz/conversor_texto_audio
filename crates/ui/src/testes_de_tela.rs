//! Testes da janela com o `egui_kittest`: comportamento, acessibilidade e capturas.
//! As capturas só são gravadas com `NARRAR_CAPTURAS=<pasta>`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Key, Modifiers, Theme, Vec2};
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, HarnessBuilder};
use narrar_nucleo::caminhos::{Motor, Tema};

use crate::app::App;
use crate::demo::DemoServico;
use crate::servico::Servico;

type Estado = (Option<App>, Arc<dyn Servico>);

fn montar(svc: DemoServico, tema: Theme, largura: f32, altura: f32) -> Harness<'static, Estado> {
    let svc: Arc<dyn Servico> = Arc::new(svc.com_tema(match tema {
        Theme::Dark => Tema::Escuro,
        Theme::Light => Tema::Claro,
    }));
    let builder: HarnessBuilder<Estado> = Harness::builder()
        .with_size(Vec2::new(largura, altura))
        .with_pixels_per_point(1.0)
        .with_theme(tema)
        .wgpu();
    let mut h = builder.build_ui_state(
        |ui, (app, svc)| {
            let app = app.get_or_insert_with(|| App::novo(ui.ctx(), svc.clone()));
            app.desenhar(ui);
        },
        (None, svc),
    );
    h.run();
    h
}

fn app<'a>(h: &'a mut Harness<'static, Estado>) -> &'a mut App {
    h.state_mut().0.as_mut().unwrap()
}

fn marcar(a: &mut App, nomes: &[&str]) {
    let achados: Vec<PathBuf> = a
        .indice
        .arquivos
        .iter()
        .filter(|f| nomes.contains(&f.nome.as_str()))
        .map(|f| f.caminho.clone())
        .collect();
    assert_eq!(
        achados.len(),
        nomes.len(),
        "arquivos de demonstração não achados"
    );
    a.marcados.extend(achados);
}

fn cenario_principal(h: &mut Harness<'static, Estado>) {
    let a = app(h);
    a.pasta = PathBuf::from("A Árvore do Ciclo Inevitável");
    marcar(a, &["Capítulo 01.md", "Capítulo 02.md", "Capítulo 04.md"]);
    h.run();
}

fn gravar(h: &mut Harness<'static, Estado>, nome: &str) {
    let Ok(pasta) = std::env::var("NARRAR_CAPTURAS") else {
        return;
    };
    std::fs::create_dir_all(&pasta).unwrap();
    let img = h.render().expect("render offscreen");
    img.save(Path::new(&pasta).join(format!("{nome}.png")))
        .unwrap();
}

const TAMANHOS: [(&str, f32, f32); 2] = [("largo", 1280.0, 800.0), ("estreito", 760.0, 900.0)];

#[test]
fn capturas_da_tela_principal() {
    for (tema, nome_tema) in [(Theme::Dark, "escuro"), (Theme::Light, "claro")] {
        for (nome, l, a) in TAMANHOS {
            let mut h = montar(DemoServico::novo().rapido(), tema, l, a);
            cenario_principal(&mut h);
            gravar(&mut h, &format!("principal-{nome_tema}-{nome}"));
        }
    }
}

#[test]
fn capturas_de_estados() {
    let mut h = montar(
        DemoServico::novo().rapido().com_motor(Motor::Ia, "alex"),
        Theme::Dark,
        1280.0,
        800.0,
    );
    cenario_principal(&mut h);
    gravar(&mut h, "natural-sem-modelo-escuro-largo");

    let mut h = montar(DemoServico::novo(), Theme::Dark, 1280.0, 800.0);
    cenario_principal(&mut h);
    app(&mut h).registro_aberto = true;
    app(&mut h).iniciar_narrar();
    esperar_trabalho_em_andamento(&mut h);
    gravar(&mut h, "narrando-escuro-largo");

    let mut h = montar(DemoServico::novo().rapido(), Theme::Light, 760.0, 900.0);
    let a = app(&mut h);
    a.busca = "capitulo 1".into();
    marcar(a, &["Capítulo 10.md"]);
    h.run();
    gravar(&mut h, "busca-claro-estreito");

    let mut h = montar(DemoServico::novo().rapido(), Theme::Dark, 1280.0, 800.0);
    for p in std::fs::read_dir(app(&mut h).svc.pastas().entrada.clone())
        .unwrap()
        .flatten()
    {
        let _ = std::fs::remove_dir_all(p.path()).or_else(|_| std::fs::remove_file(p.path()));
    }
    app(&mut h).atualizar();
    h.run();
    gravar(&mut h, "vazio-escuro-largo");

    let mut h = montar(DemoServico::novo().rapido(), Theme::Dark, 1280.0, 800.0);
    cenario_principal(&mut h);
    app(&mut h).dialogo = Some(crate::app::Dialogo::Ajustes);
    h.run();
    gravar(&mut h, "ajustes-escuro-largo");
}

fn esperar_trabalho_em_andamento(h: &mut Harness<'static, Estado>) {
    let limite = Instant::now() + Duration::from_secs(5);
    while Instant::now() < limite {
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(5));
        if app(h)
            .trabalho
            .as_ref()
            .is_some_and(|t| t.fracao.is_some_and(|f| f > 0.2))
        {
            return;
        }
    }
}

fn esperar_fim(h: &mut Harness<'static, Estado>) {
    let limite = Instant::now() + Duration::from_secs(10);
    while Instant::now() < limite {
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(5));
        let a = app(h);
        if a.trabalho.is_none()
            && a.fluxo.is_none()
            && a.escolha_rx.is_none()
            && a.dialogo.is_none()
        {
            return;
        }
    }
    panic!("o trabalho não terminou a tempo");
}

#[test]
fn nome_acessivel_em_todos_os_controles() {
    for tema in [Theme::Dark, Theme::Light] {
        for (_, l, a) in TAMANHOS {
            let mut h = montar(DemoServico::novo().rapido(), tema, l, a);
            cenario_principal(&mut h);
            h.check_accessibility();
        }
    }
}

#[test]
fn marca_persiste_entre_pastas_e_busca() {
    let mut h = montar(DemoServico::novo().rapido(), Theme::Dark, 1280.0, 800.0);
    let a = app(&mut h);
    marcar(a, &["Notas soltas.txt"]);
    a.entrar(PathBuf::from("Contos"));
    marcar(a, &["Sete portas.md"]);
    a.busca = "portas".into();
    h.run();
    assert_eq!(app(&mut h).marcados.len(), 2);
    h.get_by_label_contains("Narrar 2 arquivos");
}

#[test]
fn atalho_de_busca_foca_o_campo() {
    let mut h = montar(DemoServico::novo().rapido(), Theme::Dark, 1280.0, 800.0);
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run();
    let id = egui::Id::unique(crate::tela::ID_BUSCA);
    assert!(h.ctx.memory(|m| m.has_focus(id)));
}

#[test]
fn narrar_um_arquivo_de_ponta_a_ponta_e_cancelar_depois() {
    let mut h = montar(DemoServico::novo().rapido(), Theme::Dark, 1280.0, 800.0);
    marcar(app(&mut h), &["Notas soltas.txt"]);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    esperar_fim(&mut h);
    let a = app(&mut h);
    let audio = a.ultimo_audio.clone().expect("deveria ter gerado áudio");
    assert!(audio.is_file(), "{audio:?}");
    assert!(a.svc.pastas().texto.join("Notas soltas.md").is_file());

    marcar(app(&mut h), &["Notas soltas.txt"]);
    app(&mut h).iniciar_narrar();
    h.run_steps(3);
    assert!(
        app(&mut h).dialogo.is_some(),
        "arquivo existente deveria perguntar"
    );
    for _ in 0..2 {
        h.get_by_label("Salvar com índice").click();
        h.run_steps(3);
    }
    esperar_fim(&mut h);
    assert!(app(&mut h)
        .svc
        .pastas()
        .saida
        .join("Notas soltas 1.mp3")
        .is_file());
    assert!(app(&mut h)
        .svc
        .pastas()
        .texto
        .join("Notas soltas 1.md")
        .is_file());
}

#[test]
fn cancelar_para_todos_nao_grava_nada() {
    let mut h = montar(DemoServico::novo().rapido(), Theme::Dark, 1280.0, 800.0);
    let saida = app(&mut h).svc.pastas().saida.clone();
    std::fs::write(saida.join("Notas soltas.mp3"), b"antigo").unwrap();
    marcar(app(&mut h), &["Notas soltas.txt"]);
    app(&mut h).iniciar_narrar();
    h.run_steps(3);
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(app(&mut h).trabalho.is_none());
    assert_eq!(
        std::fs::read(saida.join("Notas soltas.mp3")).unwrap(),
        b"antigo"
    );
}

#[test]
fn esc_cancela_o_trabalho() {
    let mut h = montar(
        DemoServico::novo().com_motor(Motor::Piper, "faber"),
        Theme::Dark,
        1280.0,
        800.0,
    );
    marcar(app(&mut h), &["Notas soltas.txt", "Prólogo.md"]);
    app(&mut h).iniciar_narrar();
    esperar_trabalho_em_andamento(&mut h);
    assert!(app(&mut h).trabalho.is_some());
    h.key_press(Key::Escape);
    esperar_fim(&mut h);
    assert!(app(&mut h).trabalho.is_none());
}

#[test]
fn natural_sem_modelo_pede_confirmacao() {
    let mut h = montar(
        DemoServico::novo().rapido().com_motor(Motor::Ia, "alex"),
        Theme::Dark,
        1280.0,
        800.0,
    );
    marcar(app(&mut h), &["Notas soltas.txt"]);
    app(&mut h).iniciar_narrar();
    h.run();
    h.get_by_label("Baixar agora").click();
    esperar_fim(&mut h);
    let a = app(&mut h);
    assert!(a.ia_pronta);
    assert!(a.ultimo_audio.is_some());
}

#[test]
fn escala_e_tema_vao_para_a_config() {
    let mut h = montar(DemoServico::novo().rapido(), Theme::Dark, 1280.0, 800.0);
    app(&mut h).cfg.escala_texto = 1.3;
    h.run();
    h.run_steps(2);
    assert!((app(&mut h).svc.config().escala_texto - 1.3).abs() < 0.001);
}

#[test]
fn expressiva_sem_modelo_pede_confirmacao_e_baixa() {
    let mut h = montar(
        DemoServico::novo()
            .rapido()
            .com_motor(Motor::Qwen3, "clara"),
        Theme::Dark,
        1280.0,
        800.0,
    );
    cenario_principal(&mut h);
    gravar(&mut h, "expressiva-sem-modelo-escuro-largo");
    marcar(app(&mut h), &["Notas soltas.txt"]);
    app(&mut h).iniciar_narrar();
    h.run();
    h.get_by_label("Baixar agora").click();
    esperar_fim(&mut h);
    let a = app(&mut h);
    assert!(a.qwen3_pronta);
    assert!(!a.ia_pronta);
    assert!(a.ultimo_audio.is_some());
}

#[test]
fn expressiva_no_painel_estreito() {
    let mut h = montar(
        DemoServico::novo()
            .rapido()
            .com_motor(Motor::Qwen3, "tomas"),
        Theme::Light,
        760.0,
        900.0,
    );
    cenario_principal(&mut h);
    gravar(&mut h, "expressiva-sem-modelo-claro-estreito");
    assert_eq!(app(&mut h).voz_atual(), "tomas");
}
