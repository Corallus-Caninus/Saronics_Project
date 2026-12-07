use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use fleet_sim::model::{CargoItem, VesselView, WorldView};
use fleet_sim::{Engine, Response};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::{Frame, Terminal};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    All,
    Step,
    Repeat,
}

impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Step => "step",
            Self::Repeat => "repeat",
        }
    }

    fn help(self) -> &'static str {
        match self {
            Self::All => "playing every tick | q/Esc: quit",
            Self::Step => "Enter: next tick | q/Esc: quit",
            Self::Repeat => "repeating all ticks | q/Esc: quit",
        }
    }
}

struct Options {
    input: Option<PathBuf>,
    mode: Mode,
    delay: Duration,
}

struct FrameData {
    tick: u64,
    view: WorldView,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("fleet-viz: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let options = parse_args()?;
    let input = read_input(options.input.as_deref())?;
    let (frames, location_count) = build_frames(&input);

    if frames.is_empty() {
        return Err("no successful init or tick frames found in input".into());
    }

    run_terminal(&frames, location_count, options.mode, options.delay)?;
    Ok(())
}

fn parse_args() -> Result<Options, String> {
    let mut input = None;
    let mut mode = Mode::All;
    let mut delay = Duration::from_millis(500);
    let mut args = env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--step" => mode = Mode::Step,
            "--all" => mode = Mode::All,
            "--repeat" => mode = Mode::Repeat,
            "--delay-ms" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--delay-ms requires a value".to_string())?;
                let millis = value
                    .parse::<u64>()
                    .map_err(|_| format!("invalid delay: {value}"))?;
                delay = Duration::from_millis(millis);
            }
            "--help" | "-h" => {
                println!(
                    "Usage: fleet-viz [TRANSCRIPT] [--step|--all|--repeat] [--delay-ms N]\n\
                     \n\
                     Modes:\n\
                       --step     render one tick per Enter key\n\
                       --all      play every tick (default)\n\
                       --repeat   play every tick repeatedly\n\
                     \n\
                     If TRANSCRIPT is omitted, commands are read from stdin."
                );
                std::process::exit(0);
            }
            "-" => input = None,
            other if other.starts_with('-') => {
                return Err(format!("unknown option: {other}"));
            }
            other => input = Some(PathBuf::from(other)),
        }
    }

    Ok(Options { input, mode, delay })
}

fn read_input(path: Option<&std::path::Path>) -> io::Result<String> {
    match path {
        Some(path) => fs::read_to_string(path),
        None => {
            let mut text = String::new();
            io::stdin().read_to_string(&mut text)?;
            Ok(text)
        }
    }
}

fn build_frames(text: &str) -> (Vec<FrameData>, usize) {
    let mut engine = Engine::new();
    let mut frames = Vec::new();
    let mut location_count = 0;

    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }

        let value = serde_json::from_str::<Value>(line).ok();
        let command = value.as_ref().and_then(|value| {
            value
                .get("command")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });

        if command.as_deref() == Some("init") {
            location_count = value
                .as_ref()
                .and_then(|value| value.pointer("/parameters/travel_times"))
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
        }

        let response = engine.handle_line(line);

        if !matches!(command.as_deref(), Some("init" | "tick")) {
            continue;
        }

        if let Response::Ok(view) = response {
            frames.push(FrameData {
                tick: view.tick.0,
                view,
            });
        }
    }

    (frames, location_count)
}

fn run_terminal(
    frames: &[FrameData],
    location_count: usize,
    mode: Mode,
    delay: Duration,
) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let result = event_loop(&mut terminal, frames, location_count, mode, delay);

    disable_raw_mode().ok();
    execute!(terminal.backend_mut(), LeaveAlternateScreen).ok();
    terminal.show_cursor().ok();

    result
}

fn event_loop<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    frames: &[FrameData],
    location_count: usize,
    mode: Mode,
    delay: Duration,
) -> io::Result<()> {
    let mut index = 0;

    loop {
        terminal.draw(|frame| {
            draw_ui(
                frame,
                &frames[index],
                location_count,
                index,
                frames.len(),
                mode,
            )
        })?;

        match mode {
            Mode::Step => {
                if wait_for_step()? {
                    break;
                }
                if index + 1 < frames.len() {
                    index += 1;
                } else {
                    break;
                }
            }
            Mode::All => {
                if wait_or_quit(delay)? {
                    break;
                }
                if index + 1 < frames.len() {
                    index += 1;
                } else {
                    break;
                }
            }
            Mode::Repeat => {
                if wait_or_quit(delay)? {
                    break;
                }
                index = (index + 1) % frames.len();
            }
        }
    }

    Ok(())
}

fn wait_for_step() -> io::Result<bool> {
    loop {
        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if is_quit(key) {
                    return Ok(true);
                }
                if key.code == KeyCode::Enter {
                    return Ok(false);
                }
            }
        }
    }
}

fn wait_or_quit(duration: Duration) -> io::Result<bool> {
    let mut remaining = duration;

    loop {
        let slice = remaining.min(Duration::from_millis(50));
        if event::poll(slice)? {
            if let Event::Key(key) = event::read()? {
                if is_quit(key) {
                    return Ok(true);
                }
            }
        }

        if remaining <= slice {
            return Ok(false);
        }
        remaining -= slice;
    }
}

fn is_quit(key: KeyEvent) -> bool {
    key.code == KeyCode::Esc
        || key.code == KeyCode::Char('q')
        || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL))
}

fn draw_ui(
    frame: &mut Frame,
    data: &FrameData,
    location_count: usize,
    index: usize,
    total: usize,
    mode: Mode,
) {
    let display = display_world(&data.view);
    let count = location_count.max(display.max_location + 1);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(6),
            Constraint::Length(3),
        ])
        .split(frame.area());

    let header = format!(
        " Fleet Simulation | tick {} | frame {}/{} | locations: {} | mode: {} ",
        data.tick,
        index + 1,
        total,
        count,
        mode.label()
    );
    frame.render_widget(
        Paragraph::new(vec![Line::from(Span::styled(
            header,
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ))])
        .block(Block::default().borders(Borders::ALL)),
        chunks[0],
    );

    render_location_grid(frame, chunks[1], &display, count);
    render_transit(frame, chunks[2], &display.transit);

    frame.render_widget(
        Paragraph::new(vec![Line::from(Span::styled(
            mode.help(),
            Style::default().fg(Color::DarkGray),
        ))])
        .block(Block::default().borders(Borders::ALL)),
        chunks[3],
    );
}

struct WorldDisplay {
    dock: BTreeMap<usize, Vec<String>>,
    vessels: BTreeMap<usize, Vec<String>>,
    transit: Vec<String>,
    max_location: usize,
}

fn display_world(view: &WorldView) -> WorldDisplay {
    let mut dock: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for item in &view.cargo {
        dock.entry(item.location.index()).or_default().push(format!(
            "destination: Dock {}, Quantity: {}",
            item.destination, item.quantity
        ));
    }

    let mut vessels: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut transit = Vec::new();

    for (id, vessel) in &view.vessels {
        match vessel {
            VesselView::Idle { location, cargo } => {
                vessels
                    .entry(location.index())
                    .or_default()
                    .push(format!("{id} idle [{}]", cargo_label(cargo)));
            }
            VesselView::Docked { location, cargo } => {
                vessels
                    .entry(location.index())
                    .or_default()
                    .push(format!("{id} docked [{}]", cargo_label(cargo)));
            }
            VesselView::Transit {
                from,
                to,
                arrives_at_tick,
                cargo,
            } => transit.push(format!(
                "{id}: {} -> {} @ tick {} [{}]",
                from,
                to,
                arrives_at_tick.0,
                cargo_label(cargo)
            )),
        }
    }

    let mut max_location = 0;
    for location in dock.keys().chain(vessels.keys()) {
        max_location = max_location.max(*location);
    }

    WorldDisplay {
        dock,
        vessels,
        transit,
        max_location,
    }
}

fn render_location_grid(frame: &mut Frame, area: Rect, display: &WorldDisplay, count: usize) {
    if count == 0 {
        return;
    }

    let columns = grid_columns(count);
    let rows = count.div_ceil(columns);
    let row_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(vec![Constraint::Ratio(1, rows as u32); rows])
        .split(area);

    for row in 0..rows {
        let column_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(vec![Constraint::Ratio(1, columns as u32); columns])
            .split(row_chunks[row]);

        for column in 0..columns {
            let location = row * columns + column;
            if location < count {
                render_location_cell(frame, column_chunks[column], location, display);
            }
        }
    }
}

fn render_location_cell(frame: &mut Frame, area: Rect, location: usize, display: &WorldDisplay) {
    let cargo = display
        .dock
        .get(&location)
        .map(|items| format!("[{}]", items.join("; ")))
        .unwrap_or_else(|| "[empty]".to_string());
    let vessels = display
        .vessels
        .get(&location)
        .map(|items| items.join("; "))
        .unwrap_or_else(|| "none".to_string());

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Green))
        .title(format!(" Location {location} "));

    frame.render_widget(
        Paragraph::new(vec![
            Line::from(format!("Dock inventory: {cargo}")),
            Line::from(format!("Vessels: {vessels}")),
        ])
        .block(block)
        .wrap(Wrap { trim: true }),
        area,
    );
}

fn grid_columns(count: usize) -> usize {
    if count <= 3 {
        count.max(1)
    } else {
        (count as f64).sqrt().ceil() as usize
    }
}

fn render_transit(frame: &mut Frame, area: Rect, transit: &[String]) {
    let mut lines = vec![Line::from(Span::styled(
        "In transit",
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
    ))];

    if transit.is_empty() {
        lines.push(Line::from("  none"));
    } else {
        for vessel in transit {
            lines.push(Line::from(format!("  {vessel}")));
        }
    }

    frame.render_widget(
        Paragraph::new(lines)
            .block(Block::default().borders(Borders::ALL).title(" Movement "))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn cargo_label(cargo: &[CargoItem]) -> String {
    if cargo.is_empty() {
        "empty".to_string()
    } else {
        cargo
            .iter()
            .map(|item| {
                format!(
                    "destination: Dock {}, Quantity: {}",
                    item.destination, item.quantity
                )
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}
