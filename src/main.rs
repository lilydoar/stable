mod arena;
mod ast;
mod interpreter;
mod lexer;
mod parser;
mod stdlib;
mod tui;

use std::env;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        eprintln!("Usage: stable [--tui] <file.stbl>");
        process::exit(1);
    }

    let mut tui_mode = false;
    let mut file_path = &args[1];

    if args[1] == "--tui" {
        if args.len() < 3 {
            eprintln!("Usage: stable --tui <file.stbl>");
            process::exit(1);
        }
        tui_mode = true;
        file_path = &args[2];
    }

    let source = match fs::read_to_string(file_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Error reading {}: {}", file_path, e);
            process::exit(1);
        }
    };

    let tokens = match lexer::tokenize(&source) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("Lexer error: {}", e);
            process::exit(1);
        }
    };

    let program = match parser::parse(tokens) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Parse error: {}", e);
            process::exit(1);
        }
    };

    if tui_mode {
        if let Err(e) = tui::run_tui(program) {
            eprintln!("TUI error: {}", e);
            process::exit(1);
        }
    } else {
        let mut interp = interpreter::Interpreter::new();
        if let Err(e) = interp.run(&program) {
            eprintln!("Runtime error: {}", e);
            process::exit(1);
        }
    }
}
