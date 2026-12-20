//! Keyboard-driven desktop setup for importing and preparing a chapter.

use std::{
    io::{self, Write},
    path::PathBuf,
    sync::atomic::AtomicBool,
};

use anyhow::{Context, Result};
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyModifiers},
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};

use crate::{desktop_api::Settings, desktop_auto, desktop_import};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Folder,
    Endpoint,
    Key,
    Model,
    Target,
    Mode,
    Start,
}

pub fn launch(mut folder: PathBuf) -> Result<Option<PathBuf>> {
    let mut settings = crate::desktop_launcher::load_settings();
    let mut mode_auto = true;
    let mut selected = Field::Key;
    let mut message = String::from("Enter your API key or choose Manual to skip translation.");
    let mut stdout = io::stdout();
    terminal::enable_raw_mode().context("enable terminal input mode")?;
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = execute!(io::stdout(), ResetColor, cursor::Show, LeaveAlternateScreen);
            let _ = terminal::disable_raw_mode();
        }
    }
    let _restore = Restore;
    execute!(stdout, EnterAlternateScreen, cursor::Hide)?;
    let result = (|| -> Result<Option<PathBuf>> {
        loop {
            draw(
                &mut stdout,
                &folder,
                &settings,
                mode_auto,
                selected,
                &message,
            )?;
            match event::read()? {
                Event::Key(key) if key.kind == crossterm::event::KeyEventKind::Press => {
                    if key.code == KeyCode::Esc
                        || (key.code == KeyCode::Char('c')
                            && key.modifiers.contains(KeyModifiers::CONTROL))
                    {
                        return Ok(None);
                    }
                    if key.code == KeyCode::Tab || key.code == KeyCode::Down {
                        selected = next(selected);
                        continue;
                    }
                    if key.code == KeyCode::BackTab || key.code == KeyCode::Up {
                        selected = previous(selected);
                        continue;
                    }
                    match (selected, key.code) {
                        (Field::Folder, KeyCode::Char('b' | 'B')) => {
                            if let Some(path) =
                                rfd::FileDialog::new().set_directory(&folder).pick_folder()
                            {
                                folder = path;
                            }
                        }
                        (Field::Mode, KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')) => {
                            mode_auto = !mode_auto
                        }
                        (Field::Start, KeyCode::Enter) => {
                            if folder.join("project.json").is_file() {
                                return Ok(Some(folder));
                            }
                            if mode_auto {
                                if let Err(err) =
                                    crate::desktop_launcher::validate_api_settings(&settings)
                                {
                                    message = err.to_string();
                                    continue;
                                }
                                if settings.target.trim().is_empty() {
                                    message = "Choose a target language".into();
                                    continue;
                                }
                            }
                            draw(
                                &mut stdout,
                                &folder,
                                &settings,
                                mode_auto,
                                selected,
                                "Importing pages…",
                            )?;
                            let job = desktop_import::import_folder(&folder)?;
                            if mode_auto {
                                desktop_auto::run(
                                    &job,
                                    &settings,
                                    |status| {
                                        let _ = draw(
                                            &mut io::stdout(),
                                            &folder,
                                            &settings,
                                            mode_auto,
                                            selected,
                                            &status,
                                        );
                                    },
                                    &AtomicBool::new(false),
                                )?;
                            }
                            return Ok(Some(job));
                        }
                        (Field::Folder, KeyCode::Enter) => {
                            if let Some(path) =
                                rfd::FileDialog::new().set_directory(&folder).pick_folder()
                            {
                                folder = path;
                            }
                        }
                        (Field::Mode, KeyCode::Enter) => mode_auto = !mode_auto,
                        (_, KeyCode::Enter) => selected = next(selected),
                        (field, KeyCode::Char('u'))
                            if key.modifiers.contains(KeyModifiers::CONTROL)
                                && matches!(
                                    field,
                                    Field::Endpoint | Field::Key | Field::Model | Field::Target
                                ) =>
                        {
                            active_string_mut(field, &mut settings).clear();
                            if field == Field::Endpoint {
                                settings.key.clear();
                            }
                        }
                        (field, KeyCode::Char(ch))
                            if !ch.is_control()
                                && !key.modifiers.contains(KeyModifiers::CONTROL)
                                && matches!(
                                    field,
                                    Field::Endpoint | Field::Key | Field::Model | Field::Target
                                ) =>
                        {
                            let old_endpoint = settings.endpoint.clone();
                            active_string_mut(field, &mut settings).push(ch);
                            if field == Field::Endpoint && settings.endpoint != old_endpoint {
                                settings.key.clear();
                            }
                        }
                        (field, KeyCode::Backspace)
                            if matches!(
                                field,
                                Field::Endpoint | Field::Key | Field::Model | Field::Target
                            ) =>
                        {
                            active_string_mut(field, &mut settings).pop();
                            if field == Field::Endpoint {
                                settings.key.clear();
                            }
                        }
                        (Field::Mode, KeyCode::Char('m' | 'M')) => mode_auto = false,
                        (Field::Mode, KeyCode::Char('a' | 'A')) => mode_auto = true,
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    })();
    result
}

fn active_string_mut(field: Field, settings: &mut Settings) -> &mut String {
    match field {
        Field::Endpoint => &mut settings.endpoint,
        Field::Key => &mut settings.key,
        Field::Model => &mut settings.model,
        _ => &mut settings.target,
    }
}
fn next(field: Field) -> Field {
    match field {
        Field::Folder => Field::Endpoint,
        Field::Endpoint => Field::Key,
        Field::Key => Field::Model,
        Field::Model => Field::Target,
        Field::Target => Field::Mode,
        Field::Mode => Field::Start,
        Field::Start => Field::Folder,
    }
}
fn previous(field: Field) -> Field {
    match field {
        Field::Folder => Field::Start,
        Field::Endpoint => Field::Folder,
        Field::Key => Field::Endpoint,
        Field::Model => Field::Key,
        Field::Target => Field::Model,
        Field::Mode => Field::Target,
        Field::Start => Field::Mode,
    }
}

fn draw(
    out: &mut impl Write,
    folder: &std::path::Path,
    settings: &Settings,
    auto: bool,
    selected: Field,
    status: &str,
) -> Result<()> {
    let (w, h) = terminal::size()?;
    let mint = Color::Rgb {
        r: 108,
        g: 230,
        b: 198,
    };
    let muted = Color::Rgb {
        r: 154,
        g: 172,
        b: 191,
    };
    let white = Color::Rgb {
        r: 237,
        g: 244,
        b: 250,
    };
    let width = w.saturating_sub(4).min(84);
    let x = (w - width) / 2;
    let top = h.saturating_sub(19) / 2;
    queue!(out, ResetColor, Clear(ClearType::All))?;
    if w < 48 || h < 17 {
        queue!(
            out,
            cursor::MoveTo(0, 0),
            Print("Resize to 48 x 17 or larger")
        )?;
        out.flush()?;
        return Ok(());
    }
    let mut line = |y: u16, color: Color, value: &str| -> io::Result<()> {
        let clean: String = value
            .chars()
            .filter(|c| !c.is_control())
            .take(width as usize)
            .collect();
        queue!(
            out,
            cursor::MoveTo(x, top + y),
            SetForegroundColor(color),
            Print(clean)
        )
    };
    line(0, mint, "F U K I D A S H I    /    CHAPTER SETUP")?;
    line(1, muted, &"─".repeat(width as usize))?;
    let path = folder.display().to_string();
    let mask = if settings.key.is_empty() {
        "[ not set ]".into()
    } else {
        "•".repeat(settings.key.chars().count().min(18))
    };
    let mode = if auto {
        "‹  OCR + translate  ›"
    } else {
        "‹  Manual editor  ›"
    };
    let start = if folder.join("project.json").is_file() {
        "Open project"
    } else if auto {
        "Translate chapter"
    } else {
        "Open editor"
    };
    for (i, (field, label, val)) in [
        (Field::Folder, "Images", path.as_str()),
        (Field::Endpoint, "Endpoint", &settings.endpoint),
        (Field::Key, "API key", &mask),
        (Field::Model, "Model", &settings.model),
        (Field::Target, "Language", &settings.target),
        (Field::Mode, "Mode", mode),
        (Field::Start, "Start", start),
    ]
    .iter()
    .enumerate()
    {
        let focus = selected == *field;
        let cap = width as usize - 18;
        let v = if val.chars().count() > cap {
            format!(
                "…{}",
                val.chars()
                    .skip(val.chars().count() - cap + 1)
                    .collect::<String>()
            )
        } else {
            val.to_string()
        };
        let indicator = if focus { "▶" } else { " " };
        line(
            [3, 5, 6, 7, 8, 10, 12][i],
            if focus { mint } else { white },
            &format!("{indicator}  {label:<12} {v}"),
        )?;
    }
    line(14, muted, status)?;
    line(
        16,
        mint,
        "↑↓ Move   Enter Select   ←→ Mode   Ctrl+U Clear   Esc Exit",
    )?;
    queue!(out, ResetColor)?;
    out.flush()?;
    Ok(())
}
