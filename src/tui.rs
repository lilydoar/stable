use std::io::{self, stdout};
use std::time::{Duration, Instant};

use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    ExecutableCommand,
};
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, Wrap},
};

use crate::ast::Stmt;
use crate::interpreter::Interpreter;

pub fn run_tui(program: Vec<Stmt>, debug_log: Option<String>) -> Result<(), String> {
    // Setup terminal
    enable_raw_mode().map_err(|e| e.to_string())?;
    stdout()
        .execute(EnterAlternateScreen)
        .map_err(|e| e.to_string())?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout())).map_err(|e| e.to_string())?;

    let result = run_tui_loop(&mut terminal, program, debug_log);

    // Restore terminal
    disable_raw_mode().map_err(|e| e.to_string())?;
    stdout()
        .execute(LeaveAlternateScreen)
        .map_err(|e| e.to_string())?;

    result
}

fn run_tui_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    program: Vec<Stmt>,
    debug_log: Option<String>,
) -> Result<(), String> {
    let mut interp = Interpreter::new();
    interp.tui_mode = true;
    interp.debug_log = debug_log;

    let mut pc: usize = 0;
    let mut finished = false;
    let mut error_msg: Option<String> = None;
    let mut arena_scroll: u16 = 0;

    let frame_duration = Duration::from_millis(100); // ~10fps

    loop {
        // Run interpreter until next frame() or completion
        if !finished && error_msg.is_none() {
            let run_start = Instant::now();
            loop {
                if interp.is_done(&program, pc) {
                    finished = true;
                    break;
                }
                match interp.step(&program, &mut pc) {
                    Ok(true) => break,  // frame() was called
                    Ok(false) => {}     // keep going
                    Err(e) => {
                        error_msg = Some(e);
                        break;
                    }
                }
                // Safety: don't run for more than 2 seconds without rendering
                if run_start.elapsed() > Duration::from_secs(2) {
                    break;
                }
            }
        }

        // Draw
        terminal
            .draw(|frame| draw_ui(frame, &interp, finished, &error_msg, arena_scroll))
            .map_err(|e| e.to_string())?;

        // Handle input
        if event::poll(frame_duration).map_err(|e| e.to_string())? {
            if let Event::Key(key) = event::read().map_err(|e| e.to_string())? {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        KeyCode::Char('q') => return Ok(()),
                        KeyCode::Up => {
                            arena_scroll = arena_scroll.saturating_sub(1);
                        }
                        KeyCode::Down => {
                            arena_scroll = arena_scroll.saturating_add(1);
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

fn draw_ui(
    frame: &mut Frame,
    interp: &Interpreter,
    finished: bool,
    error_msg: &Option<String>,
    arena_scroll: u16,
) {
    let area = frame.area();

    // Split: left 60% for output, right 40% for arena
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(area);

    // Left panel: program output
    draw_output_panel(frame, chunks[0], interp, finished, error_msg);

    // Right panel: arena state
    draw_arena_panel(frame, chunks[1], interp, arena_scroll);
}

fn draw_output_panel(
    frame: &mut Frame,
    area: Rect,
    interp: &Interpreter,
    finished: bool,
    error_msg: &Option<String>,
) {
    let title = if finished {
        " Output [finished - press q] "
    } else if error_msg.is_some() {
        " Output [error - press q] "
    } else {
        " Output "
    };

    let block = Block::default().title(title).borders(Borders::ALL);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    // Show last N lines that fit
    let max_lines = inner.height as usize;
    let output = &interp.output;
    let start = if output.len() > max_lines {
        output.len() - max_lines
    } else {
        0
    };

    let mut text_lines: Vec<Line> = output[start..]
        .iter()
        .map(|s| Line::from(s.as_str()))
        .collect();

    if let Some(err) = error_msg {
        text_lines.push(Line::from(Span::styled(
            format!("ERROR: {}", err),
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        )));
    }

    let paragraph = Paragraph::new(text_lines).wrap(Wrap { trim: false });
    frame.render_widget(paragraph, inner);
}

fn draw_arena_panel(frame: &mut Frame, area: Rect, interp: &Interpreter, scroll: u16) {
    let live = interp.arena.live_slot_count();
    let total = interp.arena.total_slots();
    let free = interp.arena.free_slot_count();
    let title = format!(" Arena [live:{} total:{} free:{}] ", live, total, free);

    let block = Block::default().title(title).borders(Borders::ALL);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    // Build arena table
    let handles = interp.arena.live_handles();
    let max_rows = inner.height as usize;

    let scroll_idx = scroll as usize;
    let visible: Vec<_> = handles
        .iter()
        .skip(scroll_idx)
        .take(max_rows)
        .collect();

    let rows: Vec<Row> = visible
        .iter()
        .map(|h| {
            let val = interp.arena.get(**h);
            let type_name = val.map(|v| v.type_name()).unwrap_or("???");
            let rc = interp.arena.refcount(**h).unwrap_or(0);
            let preview = val
                .map(|v| {
                    let s = v.display(&interp.arena);
                    if s.len() > 20 {
                        format!("{}...", &s[..17])
                    } else {
                        s
                    }
                })
                .unwrap_or_else(|| "???".to_string());

            let type_style = match type_name {
                "int" => Style::default().fg(Color::Cyan),
                "float" => Style::default().fg(Color::Cyan),
                "str" => Style::default().fg(Color::Green),
                "bool" => Style::default().fg(Color::Yellow),
                "list" => Style::default().fg(Color::Magenta),
                "map" => Style::default().fg(Color::Blue),
                "fn" => Style::default().fg(Color::Red),
                "nil" => Style::default().fg(Color::DarkGray),
                _ => Style::default(),
            };

            Row::new(vec![
                Cell::from(format!("{}", h.index)),
                Cell::from(Span::styled(type_name, type_style)),
                Cell::from(format!("{}", rc)),
                Cell::from(preview),
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(5),
        Constraint::Length(5),
        Constraint::Length(3),
        Constraint::Fill(1),
    ];

    let header = Row::new(vec!["Slot", "Type", "RC", "Value"])
        .style(Style::default().add_modifier(Modifier::BOLD).fg(Color::White))
        .bottom_margin(0);

    let table = Table::new(rows, widths).header(header);
    frame.render_widget(table, inner);
}
