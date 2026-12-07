fn main() -> std::process::ExitCode {
    let servico = match narrar_ui::criar_servico() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    match narrar_ui::executar(servico) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Não consegui abrir a janela: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
