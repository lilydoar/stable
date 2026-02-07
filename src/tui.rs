use std::cell::RefCell;
use std::io::{self, stdout};
use std::rc::Rc;
use std::time::Duration;

use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    ExecutableCommand,
};
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, Wrap},
};

use crate::ast::Stmt;
use crate::interpreter::Interpreter;

const TYPE_FILTERS: &[&str] = &["int", "float", "str", "bool", "list", "map", "fn", "nil"];

struct TuiState {
    terminal: Terminal<CrosstermBackend<io::Stdout>>,
    arena_scroll: u16,
    type_filter: Option<usize>, // index into TYPE_FILTERS, None = show all
}

pub fn run_tui(program: Vec<Stmt>, debug_log: Option<String>, source_file: Option<&str>) -> Result<(), String> {
    enable_raw_mode().map_err(|e| e.to_string())?;
    stdout()
        .execute(EnterAlternateScreen)
        .map_err(|e| e.to_string())?;

    let state = Rc::new(RefCell::new(TuiState {
        terminal: Terminal::new(CrosstermBackend::new(stdout())).map_err(|e| e.to_string())?,
        arena_scroll: 0,
        type_filter: None,
    }));

    let mut interp = Interpreter::new();
    interp.tui_mode = true;
    interp.debug_log = debug_log;
    if let Some(path) = source_file {
        interp.set_source_file(path);
    }

    // Set up frame callback: when script calls frame(), this renders + handles input
    let cb_state = state.clone();
    interp.frame_callback = Some(Box::new(move |interp: &mut Interpreter| {
        let (scroll, filter) = {
            let s = cb_state.borrow();
            (s.arena_scroll, s.type_filter)
        };
        {
            let mut s = cb_state.borrow_mut();
            s.terminal
                .draw(|frame| {
                    draw_ui(frame, interp, false, &None, scroll, filter);
                })
                .map_err(|e| e.to_string())?;
        }
        let quit = handle_input(&cb_state)?;
        if quit {
            Err("[tui:quit]".to_string())
        } else {
            Ok(())
        }
    }));

    // Run the full program — frame() calls render inline via callback
    let run_result = interp.run(&program);
    interp.frame_callback = None; // drop callback, releases Rc clone

    // Check for quit signal
    let error_msg = match &run_result {
        Ok(()) => None,
        Err(e) if e.contains("[tui:quit]") => {
            cleanup_terminal();
            return Ok(());
        }
        Err(e) => Some(e.clone()),
    };

    // Post-completion loop: browse final state
    loop {
        let (scroll, filter) = {
            let s = state.borrow();
            (s.arena_scroll, s.type_filter)
        };
        {
            let mut s = state.borrow_mut();
            s.terminal
                .draw(|frame| {
                    draw_ui(frame, &interp, true, &error_msg, scroll, filter);
                })
                .map_err(|e| e.to_string())?;
        }
        let quit = handle_input(&state)?;
        if quit {
            break;
        }
    }

    cleanup_terminal();
    Ok(())
}

fn cleanup_terminal() {
    disable_raw_mode().ok();
    stdout().execute(LeaveAlternateScreen).ok();
}

/// Poll for input, update TUI state. Returns Ok(true) to quit.
fn handle_input(state: &Rc<RefCell<TuiState>>) -> Result<bool, String> {
    if event::poll(Duration::from_millis(100)).map_err(|e| e.to_string())? {
        if let Event::Key(key) = event::read().map_err(|e| e.to_string())? {
            if key.kind == KeyEventKind::Press {
                let mut s = state.borrow_mut();
                match key.code {
                    KeyCode::Char('q') => return Ok(true),
                    KeyCode::Up => {
                        s.arena_scroll = s.arena_scroll.saturating_sub(1);
                    }
                    KeyCode::Down => {
                        s.arena_scroll = s.arena_scroll.saturating_add(1);
                    }
                    KeyCode::Char('u')
                        if key.modifiers.contains(KeyModifiers::CONTROL) =>
                    {
                        s.arena_scroll = s.arena_scroll.saturating_sub(20);
                    }
                    KeyCode::Char('d')
                        if key.modifiers.contains(KeyModifiers::CONTROL) =>
                    {
                        s.arena_scroll = s.arena_scroll.saturating_add(20);
                    }
                    KeyCode::Char('f') => {
                        s.type_filter = match s.type_filter {
                            None => Some(0),
                            Some(i) if i + 1 < TYPE_FILTERS.len() => Some(i + 1),
                            Some(_) => None,
                        };
                        s.arena_scroll = 0; // reset scroll on filter change
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(false)
}

fn draw_ui(
    frame: &mut Frame,
    interp: &Interpreter,
    finished: bool,
    error_msg: &Option<String>,
    arena_scroll: u16,
    type_filter: Option<usize>,
) {
    let area = frame.area();

    // Main area + footer
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(area);

    // Split main: left 60% output, right 40% arena
    let main_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(outer[0]);

    draw_output_panel(frame, main_chunks[0], interp, finished, error_msg);
    draw_arena_panel(frame, main_chunks[1], interp, arena_scroll, type_filter);
    draw_footer(frame, outer[1], type_filter);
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
            Style::default()
                .fg(Color::Red)
                .add_modifier(Modifier::BOLD),
        )));
    }

    let paragraph = Paragraph::new(text_lines).wrap(Wrap { trim: false });
    frame.render_widget(paragraph, inner);
}

fn draw_arena_panel(
    frame: &mut Frame,
    area: Rect,
    interp: &Interpreter,
    scroll: u16,
    type_filter: Option<usize>,
) {
    let live = interp.arena.live_slot_count();
    let total = interp.arena.total_slots();
    let free = interp.arena.free_slot_count();

    let handles = interp.arena.live_handles();

    // Filter handles by type
    let filtered: Vec<_> = if let Some(fi) = type_filter {
        let filter_name = TYPE_FILTERS[fi];
        handles
            .iter()
            .filter(|h| {
                interp
                    .arena
                    .get(**h)
                    .map(|v| v.type_name() == filter_name)
                    .unwrap_or(false)
            })
            .copied()
            .collect()
    } else {
        handles
    };

    let title = if let Some(fi) = type_filter {
        format!(
            " Arena [live:{} showing:{} filter:{}] ",
            live,
            filtered.len(),
            TYPE_FILTERS[fi]
        )
    } else {
        format!(
            " Arena [live:{} total:{} free:{}] ",
            live, total, free
        )
    };

    let block = Block::default().title(title).borders(Borders::ALL);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let max_rows = inner.height as usize;
    let scroll_idx = scroll as usize;
    let visible: Vec<_> = filtered.iter().skip(scroll_idx).take(max_rows).collect();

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
        .style(
            Style::default()
                .add_modifier(Modifier::BOLD)
                .fg(Color::White),
        )
        .bottom_margin(0);

    let table = Table::new(rows, widths).header(header);
    frame.render_widget(table, inner);
}

fn draw_footer(frame: &mut Frame, area: Rect, type_filter: Option<usize>) {
    let filter_label = type_filter
        .map(|i| TYPE_FILTERS[i])
        .unwrap_or("all");
    let text = format!(
        " q:quit  \u{2191}\u{2193}:scroll  ^U/^D:\u{00BD}page  f:filter[{}]",
        filter_label
    );
    let paragraph = Paragraph::new(text).style(Style::default().fg(Color::DarkGray));
    frame.render_widget(paragraph, area);
}
