use forge_native::startup::{Desktop, Progress, ProgressWindow};
use std::{
    process::Command,
    thread,
    time::{Duration, Instant},
};

fn visible_window() -> bool {
    let result = Command::new("xdotool")
        .args(["search", "--onlyvisible", "--name", "^Some Progress$"])
        .output()
        .expect("xdotool is required for the display trace");
    if result.status.success() {
        !result.stdout.is_empty()
    } else {
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        assert!(result.stderr.is_empty(), "{result:?}");
        false
    }
}

fn wait_for_window(expected: bool) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while visible_window() != expected {
        assert!(
            Instant::now() < deadline,
            "window visibility did not become {expected}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

fn checkpoint(window: &mut ProgressWindow, phase: &str, values: (i32, i32, i32), visible: bool) {
    let (minimum, maximum, value) = values;
    assert_eq!(
        window.progress(),
        Progress {
            minimum,
            maximum,
            value
        }
    );
    assert_eq!(window.is_visible().unwrap(), visible);
    println!(
        "TRACE progress-window|{phase}|{}|{visible}|{minimum}|{maximum}|{value}|{}|{}",
        window.title(),
        window.text(),
        window.progress().percent(),
    );
}

#[test]
fn guiProgressBarWindowTest1() {
    let display = std::env::var("FORGE_PROGRESS_DISPLAY_TRACE").is_ok_and(|value| value == "1");
    let desktop = if display {
        let desktop = Desktop::for_mode(None).unwrap();
        assert!(!desktop.is_headless());
        wait_for_window(false);
        desktop
    } else {
        Desktop::headless()
    };
    let mut window = desktop.progress_window(None);
    assert_eq!(window.title(), "Some Progress");
    checkpoint(&mut window, "created", (0, 100, 50), false);

    assert_eq!(window.show().unwrap(), display);
    if display {
        wait_for_window(true);
    }
    checkpoint(&mut window, "opened", (0, 100, 50), display);
    assert_eq!(window.show().unwrap(), display);

    window.set_range(10, 160);
    checkpoint(&mut window, "range", (10, 160, 50), display);
    window.increment();
    checkpoint(&mut window, "increment", (10, 160, 51), display);
    window.set_text("Validating");
    checkpoint(&mut window, "text", (10, 160, 51), display);
    window.reset();
    checkpoint(
        &mut window,
        "positive-minimum-reset",
        (10, 160, 10),
        display,
    );
    window.set_value(500);
    checkpoint(&mut window, "maximum", (10, 160, 160), display);
    window.increment();
    checkpoint(&mut window, "increment-at-maximum", (10, 160, 160), display);
    window.set_range(20, 18);
    checkpoint(&mut window, "inverted-range", (18, 18, 18), display);
    assert_eq!(window.progress().percent(), 0);
    window.set_range(-5, 5);
    window.reset();
    checkpoint(&mut window, "reset", (-5, 5, 0), display);
    assert_eq!(window.progress().percent(), 50);

    window.dispose();
    if display {
        wait_for_window(false);
    }
    checkpoint(&mut window, "closed", (-5, 5, 0), false);
    assert_eq!(window.show().unwrap(), display);
    if display {
        wait_for_window(true);
    }
    checkpoint(&mut window, "reopened", (-5, 5, 0), display);
    drop(window);
    if display {
        wait_for_window(false);
    }
}
