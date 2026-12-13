use forge_native::startup::{ConsoleMode, Desktop, Startup};
use std::{
    fs::{self, File},
    path::PathBuf,
    process::{self, Command, ExitStatus, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = std::env::temp_dir();
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("forge-startup-{}-{id}", process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("{}: {error}", path.display()),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Probe {
    status: ExitStatus,
    output: String,
}

impl Probe {
    fn succeeded(self) -> String {
        assert!(self.status.success(), "probe failed: {}", self.output);
        self.output
    }
}

fn run(mut command: Command, override_headless: Option<bool>, remove_display: bool) -> Probe {
    let scratch = Scratch::new();
    command
        .env_remove("FORGE_HEADLESS")
        .env("XDG_CONFIG_HOME", scratch.0.join("config"))
        .env("XDG_CACHE_HOME", scratch.0.join("cache"))
        .env("APPDATA", &scratch.0)
        .env("LOCALAPPDATA", &scratch.0)
        .env("FORGE_HOME", scratch.0.join("empty-forge-installation"))
        .current_dir(&scratch.0);
    if let Some(headless) = override_headless {
        command.env("FORGE_HEADLESS", headless.to_string());
    }
    if remove_display {
        command.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    }
    let logfile = scratch.0.join("child.log");
    let log = File::create(&logfile).unwrap();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            let output = fs::read_to_string(&logfile).unwrap();
            return Probe { status, output };
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "headless probe timed out: {}",
                fs::read_to_string(&logfile).unwrap()
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
}

const PROBE_ENTRY: &str = "FORGE_STARTUP_TEST_PROBE";

fn is_probe(test: &str) -> bool {
    std::env::var(PROBE_ENTRY).is_ok_and(|value| value == test)
}

// Each existing test doubles as its own subprocess entry point.
fn fork_test(test: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            &format!("HeadlessStartupTest::{test}"),
            "--nocapture",
        ])
        .env(PROBE_ENTRY, test);
    command
}

fn executable(args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_forge-native"));
    command.args(args);
    command
}

#[test]
fn guiDesktopLoadsHeadless() {
    let name = "guiDesktopLoadsHeadless";
    if is_probe(name) {
        let desktop = Desktop::for_mode(None).unwrap();
        println!("screenScale={:.1}", desktop.screen_scale());
        return;
    }
    let mut command = fork_test(name);
    command.env("GDK_SCALE", "3");
    let output = run(command, Some(true), true).succeeded();
    assert!(output.contains("screenScale=1.0"), "{output}");
}

#[test]
fn dialogsDegradeHeadless() {
    let name = "dialogsDegradeHeadless";
    if is_probe(name) {
        let desktop = Desktop::for_mode(None).unwrap();
        println!(
            "optionDialog={}",
            desktop.show_option_dialog("msg", "title", &[], 0)
        );
        println!(
            "inputDialog={}",
            desktop
                .show_input_dialog("msg", "title", Some("keep-me"), &[], false)
                .unwrap()
        );
        println!(
            "inputDialogNullInitial={}",
            desktop
                .show_input_dialog("msg", "title", None, &[], false)
                .unwrap()
        );
        assert_eq!(
            desktop.show_option_dialog("confirm", "title", &["Yes", "No"], 0),
            -1
        );
        assert_eq!(
            desktop
                .show_input_dialog("msg", "title", None, &["first", "second"], false)
                .as_deref(),
            Some("first")
        );
        assert_eq!(
            desktop
                .show_input_dialog("msg", "title", None, &[], true)
                .as_deref(),
            Some("0")
        );
        return;
    }
    let output = run(fork_test(name), Some(true), true).succeeded();
    assert!(output.contains("optionDialog=-1"), "{output}");
    assert!(output.contains("inputDialog=keep-me"), "{output}");
    assert!(
        output.lines().any(|line| line == "inputDialogNullInitial="),
        "{output}"
    );
    assert!(!output.contains("inputDialogNullInitial=null"), "{output}");
}

#[test]
fn mainStartsHeadless() {
    let output = run(executable(&["server"]), None, true).succeeded();
    assert!(output.contains("Dedicated server mode"), "{output}");
    assert!(!output.contains("HeadlessException"), "{output}");
}

#[test]
fn mainForcesHeadlessUnlessUserSaysOtherwise() {
    let name = "mainForcesHeadlessUnlessUserSaysOtherwise";
    if is_probe(name) {
        let startup = Startup::from_args(&["server".into()]).unwrap();
        assert_eq!(startup.mode, Some(ConsoleMode::Server));
        println!("FORGE_HEADLESS={}", startup.desktop.is_headless());
        return;
    }
    let forced = run(fork_test(name), None, false).succeeded();
    assert!(forced.contains("FORGE_HEADLESS=true"), "{forced}");

    let explicit = run(fork_test(name), Some(false), false).succeeded();
    assert!(explicit.contains("FORGE_HEADLESS=false"), "{explicit}");
}

#[test]
fn commandLineModesAreRecognized() {
    assert_eq!(ConsoleMode::from_name("sim"), Some(ConsoleMode::Sim));
    assert_eq!(ConsoleMode::from_name("parse"), Some(ConsoleMode::Parse));
    assert_eq!(ConsoleMode::from_name("server"), Some(ConsoleMode::Server));
    assert_eq!(ConsoleMode::from_name(""), None);
    assert_eq!(ConsoleMode::from_name("garbage"), None);

    let fixture = |name| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(name)
    };
    let decks = fixture("decks");
    let result = run(
        executable(&[
            "SiM",
            "-D",
            decks.to_str().unwrap(),
            "-d",
            "meadow",
            "woodland.dck",
            "-n",
            "2",
            "-s",
            "42",
            "-mc",
            "off",
            "-q",
        ]),
        None,
        true,
    )
    .succeeded();
    assert!(result.contains("Simulation mode"), "{result}");
    let legacy = run(
        executable(&[
            fixture("decks/meadow.dck").to_str().unwrap(),
            fixture("decks/woodland.dck").to_str().unwrap(),
            "2",
            "42",
        ]),
        None,
        true,
    )
    .succeeded();
    assert!(legacy.starts_with("games=2 "), "{legacy}");
    assert_eq!(
        result.strip_prefix("Simulation mode\n"),
        Some(legacy.as_str())
    );

    let result = run(
        executable(&["parse", fixture("cards/forest.txt").to_str().unwrap()]),
        None,
        true,
    )
    .succeeded();
    assert_eq!(result.trim(), "Forest");
}
