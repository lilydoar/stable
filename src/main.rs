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
        eprintln!("Usage: stable [--tui] [--debug <logfile>] <file.stbl>");
        process::exit(1);
    }

    let mut tui_mode = false;
    let mut debug_log: Option<String> = None;
    let mut file_path: Option<&str> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--tui" => tui_mode = true,
            "--debug" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("--debug requires a log file path");
                    process::exit(1);
                }
                debug_log = Some(args[i].clone());
            }
            arg if !arg.starts_with("--") => {
                file_path = Some(arg);
            }
            other => {
                eprintln!("Unknown flag: {}", other);
                process::exit(1);
            }
        }
        i += 1;
    }

    let file_path = match file_path {
        Some(p) => p,
        None => {
            eprintln!("Usage: stable [--tui] [--debug <logfile>] <file.stbl>");
            process::exit(1);
        }
    };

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
        if let Err(e) = tui::run_tui(program, debug_log) {
            eprintln!("TUI error: {}", e);
            process::exit(1);
        }
    } else {
        let mut interp = interpreter::Interpreter::new();
        interp.debug_log = debug_log;
        if let Err(e) = interp.run(&program) {
            eprintln!("Runtime error: {}", e);
            process::exit(1);
        }
    }
}
