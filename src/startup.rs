//! Select a presentation mode before any display-dependent service is used.
mod progress;
pub use progress::{Progress, ProgressWindow};
use std::{io, process::Command, sync::OnceLock};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsoleMode {
    Sim,
    Parse,
    Server,
}

impl ConsoleMode {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "sim" => Some(Self::Sim),
            "parse" => Some(Self::Parse),
            "server" => Some(Self::Server),
            _ => None,
        }
    }
}

pub struct Startup {
    pub mode: Option<ConsoleMode>,
    pub desktop: Desktop,
}

impl Startup {
    pub fn from_args(args: &[String]) -> Result<Self, String> {
        let mode = args
            .first()
            .and_then(|name| ConsoleMode::from_name(&name.to_ascii_lowercase()));
        Ok(Self {
            mode,
            desktop: Desktop::for_mode(mode)?,
        })
    }
}

pub struct Desktop {
    headless: bool,
    scale: OnceLock<f32>,
}

impl Desktop {
    pub fn headless() -> Self {
        Self {
            headless: true,
            scale: OnceLock::new(),
        }
    }

    pub fn for_mode(mode: Option<ConsoleMode>) -> Result<Self, String> {
        let headless = match std::env::var("FORGE_HEADLESS") {
            Ok(value) if value.eq_ignore_ascii_case("true") => true,
            Ok(value) if value.eq_ignore_ascii_case("false") => false,
            Ok(_) | Err(std::env::VarError::NotUnicode(_)) => {
                return Err("FORGE_HEADLESS must be true or false".into());
            }
            Err(std::env::VarError::NotPresent) => mode.is_some() || !has_display(),
        };
        Ok(Self {
            headless,
            scale: OnceLock::new(),
        })
    }

    pub fn is_headless(&self) -> bool {
        self.headless
    }

    pub fn progress_window(&self, title: Option<&str>) -> ProgressWindow {
        ProgressWindow::new(title, self.headless)
    }

    pub fn screen_scale(&self) -> f32 {
        *self.scale.get_or_init(|| {
            if self.headless {
                return 1.0;
            }
            std::env::var("GDK_SCALE")
                .ok()
                .and_then(|scale| scale.parse::<u32>().ok())
                .filter(|&scale| scale > 0)
                .map_or(1.0, |scale| scale as f32)
        })
    }

    pub fn show_option_dialog(
        &self,
        message: &str,
        title: &str,
        options: &[&str],
        default: usize,
    ) -> i32 {
        if self.headless {
            report("headless", title, message, "dismissed, no option chosen");
            return -1;
        }
        match select(message, title, options, Some(default)) {
            Ok(selection) => selection
                .and_then(|index| i32::try_from(index).ok())
                .unwrap_or(-1),
            Err(_) => {
                report(
                    "display unavailable",
                    title,
                    message,
                    "dismissed, no option chosen",
                );
                -1
            }
        }
    }

    pub fn show_input_dialog(
        &self,
        message: &str,
        title: &str,
        initial: Option<&str>,
        options: &[&str],
        numeric: bool,
    ) -> Option<String> {
        let fallback = |kind| {
            let value = initial
                .or_else(|| options.first().copied())
                .unwrap_or(if numeric { "0" } else { "" });
            report(
                kind,
                title,
                message,
                &format!("using initial input: {value}"),
            );
            Some(value.to_owned())
        };
        if self.headless {
            return fallback("headless");
        }
        let result = if options.is_empty() {
            let mut command = prompt("--entry", message, title);
            command.arg(format!("--entry-text={}", initial.unwrap_or_default()));
            dialog_output(&mut command)
        } else {
            let selected =
                initial.and_then(|input| options.iter().position(|&value| value == input));
            select(message, title, options, selected)
                .map(|selection| selection.map(|index| options[index].to_owned()))
        };
        result.unwrap_or_else(|_| fallback("display unavailable"))
    }
}

fn has_display() -> bool {
    cfg!(any(target_os = "windows", target_os = "macos"))
        || ["DISPLAY", "WAYLAND_DISPLAY"]
            .iter()
            .any(|key| std::env::var_os(key).is_some_and(|display| !display.is_empty()))
}

fn report(kind: &str, title: &str, message: &str, outcome: &str) {
    eprintln!("[{kind}] {title}: {message} ({outcome})");
}

fn prompt(mode: &str, message: &str, title: &str) -> Command {
    let mut command = Command::new("zenity");
    command
        .arg(mode)
        .arg(format!("--title={title}"))
        .arg(format!("--text={message}"));
    command
}

fn select(
    message: &str,
    title: &str,
    options: &[&str],
    selected: Option<usize>,
) -> io::Result<Option<usize>> {
    if options.is_empty() {
        return Ok(dialog_output(&mut prompt("--info", message, title))?.map(|_| 0));
    }
    let mut command = prompt("--list", message, title);
    command.args([
        "--radiolist",
        "--column=Selected",
        "--column=Index",
        "--column=Option",
        "--hide-column=2",
        "--print-column=2",
        "--hide-header",
        "--",
    ]);
    for (index, option) in options.iter().enumerate() {
        command
            .arg(if Some(index) == selected {
                "TRUE"
            } else {
                "FALSE"
            })
            .arg(index.to_string())
            .arg(option);
    }
    let index = dialog_output(&mut command)?.and_then(|output| output.parse::<usize>().ok());
    Ok(index.filter(|&index| index < options.len()))
}

fn dialog_output(command: &mut Command) -> io::Result<Option<String>> {
    let output = command.output()?;
    if output.status.success() {
        let text = String::from_utf8_lossy(&output.stdout);
        Ok(Some(text.strip_suffix('\n').unwrap_or(&text).to_owned()))
    } else if output.status.code() == Some(1) && output.stderr.is_empty() {
        Ok(None)
    } else {
        Err(io::Error::other("could not display desktop dialog"))
    }
}
