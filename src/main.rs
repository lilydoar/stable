mod arena;
mod ast;
mod interpreter;
mod lexer;
mod parser;
mod stdlib;
mod tui;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::process;

fn print_usage() {
    eprintln!("stable - a toy scripting language where everything is a slotmap");
    eprintln!();
    eprintln!("Usage:");
    eprintln!("  stable <file.stbl>                Run a program");
    eprintln!("  stable --repl                     Interactive REPL");
    eprintln!("  stable --tui <file.stbl>          Run with arena visualizer TUI");
    eprintln!();
    eprintln!("Options:");
    eprintln!("  --debug <logfile>    Write debug output to a file");
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }

    let mut tui_mode = false;
    let mut repl_mode = false;
    let mut debug_log: Option<String> = None;
    let mut file_path: Option<&str> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--tui" => tui_mode = true,
            "--repl" => repl_mode = true,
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

    if repl_mode {
        run_repl(debug_log);
        return;
    }

    let file_path = match file_path {
        Some(p) => p,
        None => {
            print_usage();
            process::exit(1);
        }
    };

    let source = match fs::read_to_string(file_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read '{}': {}", file_path, e);
            process::exit(1);
        }
    };

    let tokens = match lexer::tokenize(&source) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{}: {}", file_path, e);
            process::exit(1);
        }
    };

    let program = match parser::parse(tokens) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{}: {}", file_path, e);
            process::exit(1);
        }
    };

    if tui_mode {
        if let Err(e) = tui::run_tui(program, debug_log, Some(file_path)) {
            eprintln!("error: {}", e);
            process::exit(1);
        }
    } else {
        let mut interp = interpreter::Interpreter::new();
        interp.debug_log = debug_log;
        interp.set_source_file(file_path);
        if let Err(e) = interp.run(&program) {
            eprintln!("{}: {}", file_path, e);
            process::exit(1);
        }
    }
}

fn run_repl(debug_log: Option<String>) {
    println!("stable repl (type 'quit' to exit)");
    let mut interp = interpreter::Interpreter::new();
    interp.debug_log = debug_log;

    loop {
        print!(">> ");
        let _ = io::stdout().flush();

        let mut line = String::new();
        match io::stdin().read_line(&mut line) {
            Ok(0) => break,        // EOF
            Err(_) => break,
            Ok(_) => {}
        }

        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "quit" {
            break;
        }

        let tokens = match lexer::tokenize(line) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("Error: {}", e);
                continue;
            }
        };

        let stmts = match parser::parse(tokens) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Error: {}", e);
                continue;
            }
        };

        for stmt in &stmts {
            match interp.run_repl_stmt(stmt) {
                Ok(Some(display)) => println!("{}", display),
                Ok(None) => {}
                Err(e) => {
                    eprintln!("Error: {}", e);
                    break;
                }
            }
        }
    }
}
