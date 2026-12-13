//! A bounded progress model with an optional desktop window.
use std::{
    io::{self, Write},
    process::{Child, ChildStdin, Stdio},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Progress {
    pub minimum: i32,
    pub maximum: i32,
    pub value: i32,
}

impl Progress {
    /// Convert document units to the whole percent rendered by the desktop adapter.
    pub fn percent(self) -> u8 {
        let span = i64::from(self.maximum) - i64::from(self.minimum);
        if span <= 0 {
            return 0;
        }
        let completed = (i64::from(self.value) - i64::from(self.minimum)).clamp(0, span);
        ((completed * 100 + span / 2) / span) as u8
    }
}

pub struct ProgressWindow {
    title: String,
    text: String,
    progress: Progress,
    headless: bool,
    window: Option<Window>,
}

impl ProgressWindow {
    pub(super) fn new(title: Option<&str>, headless: bool) -> Self {
        Self {
            title: title.unwrap_or("Some Progress").to_owned(),
            text: String::new(),
            progress: Progress {
                minimum: 0,
                maximum: 100,
                value: 50,
            },
            headless,
            window: None,
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn progress(&self) -> Progress {
        self.progress
    }

    pub fn set_range(&mut self, minimum: i32, maximum: i32) {
        let previous = self.progress.percent();
        self.progress.minimum = minimum.min(maximum);
        self.progress.maximum = maximum;
        self.progress.value = self.progress.value.clamp(self.progress.minimum, maximum);
        self.publish_percent(previous);
    }

    pub fn set_value(&mut self, value: i32) {
        let previous = self.progress.percent();
        self.progress.value = value.clamp(self.progress.minimum, self.progress.maximum);
        self.publish_percent(previous);
    }

    pub fn increment(&mut self) {
        self.set_value(self.progress.value.wrapping_add(1));
    }

    pub fn reset(&mut self) {
        self.set_value(0);
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: &str) {
        self.text = text.to_owned();
        let label = text.lines().collect::<Vec<_>>().join(" ");
        self.publish(|input| writeln!(input, "# {label}"));
    }

    /// Open the window when the desktop has a display. The model also works headless.
    pub fn show(&mut self) -> io::Result<bool> {
        if self.headless {
            return Ok(false);
        }
        if self.is_visible()? {
            return Ok(true);
        }
        // Zenity interprets the initial --text as Pango markup. Progress text
        // sent through its input stream is displayed literally.
        let label = self
            .text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let child = super::prompt("--progress", &label, &self.title)
            .arg(format!("--percentage={}", self.progress.percent()))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        self.window = Some(Window { child });
        Ok(true)
    }

    pub fn is_visible(&mut self) -> io::Result<bool> {
        let Some(window) = &mut self.window else {
            return Ok(false);
        };
        if window.child.try_wait()?.is_some() {
            self.window = None;
        }
        Ok(self.window.is_some())
    }

    pub fn dispose(&mut self) {
        self.window = None;
    }

    fn publish_percent(&mut self, previous: u8) {
        let next = self.progress.percent();
        if previous != next {
            self.publish(|input| writeln!(input, "{next}"));
        }
    }

    fn publish(&mut self, write: impl FnOnce(&mut ChildStdin) -> io::Result<()>) {
        if let Some(input) = self
            .window
            .as_mut()
            .and_then(|window| window.child.stdin.as_mut())
            && write(input).is_err()
        {
            self.dispose();
        }
    }
}

struct Window {
    child: Child,
}

impl Drop for Window {
    fn drop(&mut self) {
        self.child.stdin.take();
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
