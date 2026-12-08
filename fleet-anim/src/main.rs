use std::env;
use std::fs;
use std::io;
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
use ratatui::layout::{Constraint, Direction, Layout, Margin};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::{Frame, Terminal};
use serde_json::Value;

struct Options {
    input: PathBuf,
    once: bool,
    delay: Duration,
    steps: usize,
}

struct FrameData {
    view: WorldView,
    error: bool,
}

struct Loaded {
    frames: Vec<FrameData>,
    location_count: usize,
    travel_times: Vec<Vec<u64>>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("fleet-anim: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let options = parse_args()?;
    let text = fs::read_to_string(&options.input)?;
    let loaded = load_frames(&text);

    if loaded.frames.is_empty() {
        return Err("no successful init or tick frames found".into());
    }

    run_terminal(&loaded, &options)?;
    Ok(())
}

fn parse_args() -> Result<Options, String> {
    let mut input = PathBuf::from("demo/ndjson/short.ndjson");
    let mut once = false;
    let mut delay = Duration::from_millis(120);
    let mut steps = 3usize;
    let mut args = env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--once" => once = true,
            "--loop" => once = false,
            "--delay-ms" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--delay-ms requires a value".to_string())?;
                let millis = value
                    .parse::<u64>()
                    .map_err(|_| format!("invalid delay: {value}"))?;
                delay = Duration::from_millis(millis);
            }
            "--steps" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--steps requires a value".to_string())?;
                steps = value
                    .parse::<usize>()
                    .map_err(|_| format!("invalid steps: {value}"))?;
                if steps == 0 {
                    return Err("--steps must be greater than zero".to_string());
                }
            }
            "--help" | "-h" => {
                println!(
                    "Usage: fleet-anim [TRANSCRIPT] [--once|--loop] [--delay-ms N] [--steps N]\n\
                     \n\
                     Defaults:\n\
                       TRANSCRIPT   demo/ndjson/short.ndjson\n\
                       mode         loop\n\
                       delay        120 ms\n\
                       steps        3 subframes per tick"
                );
                std::process::exit(0);
            }
            other if other.starts_with('-') => return Err(format!("unknown option: {other}")),
            other => input = PathBuf::from(other),
        }
    }

    Ok(Options {
        input,
        once,
        delay,
        steps,
    })
}

fn load_frames(text: &str) -> Loaded {
    let mut engine = Engine::new();
    let mut frames = Vec::new();
    let mut location_count = 0;
    let mut travel_times = Vec::new();
    let mut pending_error = false;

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
            if let Some(rows) = value
                .as_ref()
                .and_then(|value| value.pointer("/parameters/travel_times"))
                .and_then(Value::as_array)
            {
                location_count = rows.len();
                travel_times = rows
                    .iter()
                    .map(|row| {
                        row.as_array()
                            .map(|values| {
                                values
                                    .iter()
                                    .map(|value| value.as_u64().unwrap_or(0))
                                    .collect()
                            })
                            .unwrap_or_default()
                    })
                    .collect();
            }
        }

        match engine.handle_line(line) {
            Response::Ok(view) => {
                if matches!(command.as_deref(), Some("init" | "tick")) {
                    frames.push(FrameData {
                        view,
                        error: pending_error,
                    });
                    pending_error = false;
                }
            }
            Response::Error(_) => pending_error = true,
        }
    }

    if pending_error {
        if let Some(last) = frames.last_mut() {
            last.error = true;
        }
    }

    Loaded {
        frames,
        location_count,
        travel_times,
    }
}

fn run_terminal(loaded: &Loaded, options: &Options) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let result = play(&mut terminal, loaded, options);

    disable_raw_mode().ok();
    execute!(terminal.backend_mut(), LeaveAlternateScreen).ok();
    terminal.show_cursor().ok();

    result
}

fn play<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    loaded: &Loaded,
    options: &Options,
) -> io::Result<()> {
    let mut frame_index = 0usize;
    let mut step = 0usize;

    loop {
        let frame = &loaded.frames[frame_index];
        let offset = step as f64 / options.steps as f64;
        terminal.draw(|terminal_frame| {
            draw_ui(terminal_frame, frame, loaded, frame_index, step, offset)
        })?;

        if wait_or_quit(options.delay)? {
            break;
        }

        step += 1;
        if step >= options.steps {
            step = 0;
            frame_index += 1;
            if frame_index >= loaded.frames.len() {
                if options.once {
                    break;
                }
                frame_index = 0;
            }
        }
    }

    Ok(())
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
    loaded: &Loaded,
    frame_index: usize,
    step: usize,
    offset: f64,
) {
    let area = frame.area();
    let border_style = if data.error {
        Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    frame.render_widget(
        Block::default()
            .borders(Borders::ALL)
            .border_style(border_style),
        area,
    );

    let inner = area.inner(Margin {
        vertical: 1,
        horizontal: 2,
    });
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(8),
            Constraint::Length(1),
        ])
        .split(inner);

    let tick = data.view.tick.0;
    let frame_label = if data.error { "ERROR BYPASSED" } else { "ok" };
    let throbber = ["-", "|", "/"][step % 3];
    let header = format!(
        " Fleet Animation | tick {} | frame {}/{} | {} | {} ",
        tick,
        frame_index + 1,
        loaded.frames.len(),
        throbber,
        frame_label
    );
    frame.render_widget(
        Paragraph::new(vec![Line::from(Span::styled(
            header,
            if data.error {
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            },
        ))]),
        chunks[0],
    );

    let map_width = chunks[1].width.saturating_sub(2) as usize;
    let map_height = chunks[1].height.saturating_sub(2) as usize;
    let map = map_lines(
        &data.view,
        loaded.location_count,
        &loaded.travel_times,
        offset,
        map_width,
        map_height,
    );
    frame.render_widget(
        Paragraph::new(map)
            .block(Block::default().borders(Borders::ALL).title(" River "))
            .wrap(Wrap { trim: false }),
        chunks[1],
    );

    frame.render_widget(
        Paragraph::new(detail_lines(
            &data.view,
            loaded.location_count,
            chunks[2].width as usize,
        ))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Cargo and vessels "),
        )
        .wrap(Wrap { trim: true }),
        chunks[2],
    );

    frame.render_widget(
        Paragraph::new(vec![Line::from(Span::styled(
            "q/Esc: quit | D2x1 = destination Dock 2, quantity 1",
            Style::default().fg(Color::DarkGray),
        ))]),
        chunks[3],
    );
}

fn map_lines(
    view: &WorldView,
    location_count: usize,
    travel: &[Vec<u64>],
    offset: f64,
    width: usize,
    height: usize,
) -> Vec<Line<'static>> {
    if width == 0 {
        return Vec::new();
    }

    let positions = dock_positions(location_count, width);
    let mut lines = Vec::new();
    lines.push(Line::from("~".repeat(width)));

    let mut labels = vec![' '; width];
    for (index, position) in positions.iter().enumerate() {
        let label = format!("[Dock {index}]");
        place(&mut labels, &label, *position);
    }
    lines.push(Line::from(labels.iter().collect::<String>()));

    let mut cargo = vec![' '; width];
    for (index, position) in positions.iter().enumerate() {
        let items = view
            .cargo
            .iter()
            .filter(|item| item.location.index() == index)
            .map(|item| format!("D{}x{}", item.destination.index(), item.quantity.get()))
            .collect::<Vec<_>>();
        let text = if items.is_empty() {
            "-".to_string()
        } else {
            items.join(",")
        };
        place(&mut cargo, &text, *position);
    }
    lines.push(Line::from(cargo.iter().collect::<String>()));

    let lane_capacity = height.saturating_sub(4).max(1);
    let lanes = view.vessels.len().min(lane_capacity).max(1);
    for lane in 0..lanes {
        let mut line = vec![' '; width];
        for (index, (id, vessel)) in view.vessels.iter().enumerate() {
            if index % lanes != lane {
                continue;
            }
            if let Some(x) = vessel_position(vessel, view.tick.0, offset, travel, &positions) {
                let cargo = match vessel {
                    VesselView::Idle { cargo, .. }
                    | VesselView::Docked { cargo, .. }
                    | VesselView::Transit { cargo, .. } => cargo_label(cargo),
                };
                let label = if cargo == "empty" {
                    format!("{id}@")
                } else {
                    format!("{id}@[{cargo}]")
                };
                let label_width = label.chars().count();
                let x = x.min(width.saturating_sub(label_width));
                place(&mut line, &label, x);
            }
        }
        lines.push(Line::from(line.iter().collect::<String>()));
    }

    lines.push(Line::from("~".repeat(width)));
    lines
}

fn dock_positions(count: usize, width: usize) -> Vec<usize> {
    if count == 0 {
        return Vec::new();
    }

    let label_width = 10.min(width.saturating_sub(2));
    let left = 4.min(width.saturating_sub(label_width + 1) / 2);
    let right = width.saturating_sub(label_width + left);
    (0..count)
        .map(|index| {
            if count == 1 {
                width.saturating_sub(label_width) / 2
            } else {
                left + (right.saturating_sub(left) * index / (count - 1))
            }
        })
        .collect()
}

fn vessel_position(
    vessel: &VesselView,
    tick: u64,
    offset: f64,
    travel: &[Vec<u64>],
    positions: &[usize],
) -> Option<usize> {
    match vessel {
        VesselView::Idle { location, .. } | VesselView::Docked { location, .. } => {
            positions.get(location.index()).copied()
        }
        VesselView::Transit {
            from,
            to,
            arrives_at_tick,
            ..
        } => {
            let from_index = from.index();
            let to_index = to.index();
            let from_x = *positions.get(from_index)? as f64;
            let to_x = *positions.get(to_index)? as f64;
            let duration = travel
                .get(from_index)
                .and_then(|row| row.get(to_index))
                .copied()
                .unwrap_or(1) as f64;
            let departure = arrives_at_tick.0 as f64 - duration;
            let progress = ((tick as f64 + offset) - departure) / duration;
            let progress = progress.clamp(0.0, 1.0);
            Some((from_x + (to_x - from_x) * progress).round() as usize)
        }
    }
}

fn place(line: &mut [char], text: &str, x: usize) {
    for (offset, character) in text.chars().enumerate() {
        let position = x + offset;
        if position < line.len() {
            line[position] = character;
        }
    }
}

fn detail_lines(view: &WorldView, location_count: usize, width: usize) -> Vec<Line<'static>> {
    let mut left = Vec::new();
    for location in 0..location_count {
        let mut items = Vec::new();
        for item in &view.cargo {
            if item.location.index() == location {
                items.push(format!(
                    "D{}x{}",
                    item.destination.index(),
                    item.quantity.get()
                ));
            }
        }
        let cargo = if items.is_empty() {
            "[empty]".to_string()
        } else {
            format!("[{}]", items.join("; "))
        };
        left.push(format!("Dock {location}: {cargo}"));
    }

    let mut right = Vec::new();
    for (id, vessel) in &view.vessels {
        let state = match vessel {
            VesselView::Idle { location, .. } => format!("idle D{}", location.index()),
            VesselView::Docked { location, .. } => format!("docked D{}", location.index()),
            VesselView::Transit {
                from,
                to,
                arrives_at_tick,
                ..
            } => format!(
                "sailing D{} -> D{} @ tick {}",
                from.index(),
                to.index(),
                arrives_at_tick.0
            ),
        };
        let cargo = match vessel {
            VesselView::Idle { cargo, .. }
            | VesselView::Docked { cargo, .. }
            | VesselView::Transit { cargo, .. } => cargo_label(cargo),
        };
        right.push(format!("{id}: {state} [{cargo}]"));
    }

    let rows = left.len().max(right.len());
    let left_width = (width / 2).max(20);
    (0..rows)
        .map(|index| {
            let left_text = left.get(index).cloned().unwrap_or_default();
            let right_text = right.get(index).cloned().unwrap_or_default();
            Line::from(format!("{left_text:<left_width$}  {right_text}"))
        })
        .collect()
}

fn cargo_label(cargo: &[CargoItem]) -> String {
    if cargo.is_empty() {
        "empty".to_string()
    } else {
        cargo
            .iter()
            .map(|item| format!("D{}x{}", item.destination.index(), item.quantity.get()))
            .collect::<Vec<_>>()
            .join("; ")
    }
}
