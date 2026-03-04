use colored::Colorize;
use std::io::IsTerminal;

const LIMEN_ASCII: &str = r#"██╗     ██╗███╗   ███╗███████╗███╗   ██╗
██║     ██║████╗ ████║██╔════╝████╗  ██║
██║     ██║██╔████╔██║█████╗  ██╔██╗ ██║
██║     ██║██║╚██╔╝██║██╔══╝  ██║╚██╗██║
███████╗██║██║ ╚═╝ ██║███████╗██║ ╚████║
╚══════╝╚═╝╚═╝     ╚═╝╚══════╝╚═╝  ╚═══╝
"#;

/// 概要:
/// 対話端末(TTY)でのみ起動バナーを表示する。
pub fn print_banner() {
    if !std::io::stdout().is_terminal() {
        return;
    }

    println!("{}", LIMEN_ASCII.bright_cyan());
    println!("{}", "execution boundary".bright_black());
    println!();
}
