slint::include_modules!();

use crate::engine::{self, Action, Download, Event, Spec, Status};
use crate::probe::RangeSupport;
use crate::settings::Settings;
use crate::verification::sha256_value;
use slint::{SharedString, VecModel};
use std::rc::Rc;
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

const CONNECTION_WAIT: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Active,
    Queue,
    Done,
    Errors,
}

impl Filter {
    const ITEMS: [Self; 5] = [
        Self::All,
        Self::Active,
        Self::Queue,
        Self::Done,
        Self::Errors,
    ];

    fn matches(self, status: Status) -> bool {
        match self {
            Self::All => status != Status::Removed,
            Self::Active => matches!(status, Status::Active | Status::Verifying),
            Self::Queue => matches!(status, Status::Waiting | Status::Paused),
            Self::Done => status == Status::Complete,
            Self::Errors => status == Status::Error,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::All => "Усі завантаження",
            Self::Active => "Активні",
            Self::Queue => "Черга",
            Self::Done => "Завершені",
            Self::Errors => "Помилки",
        }
    }

    fn empty_title(self) -> &'static str {
        match self {
            Self::All => "Завантажень ще немає",
            Self::Active => "Немає активних завантажень",
            Self::Queue => "Черга порожня",
            Self::Done => "Завершених завантажень ще немає",
            Self::Errors => "Помилок завантаження немає",
        }
    }
}

/// Успільнений стан, доступний з UI-потоку (замикання Slint працюють на ньому же).
struct ViewState {
    window: slint::Weak<MainWindow>,
    actions: Sender<Action>,
    settings_dir: PathBuf,
    settings: Settings,
    downloads: Vec<Download>,
    filter: Filter,
    counts: [i32; 5],
    last_progress: HashMap<String, (u64, Instant)>,
    connected: bool,
    /// Moment after which a shown toast is dismissed automatically.
    toast_clear_at: Option<Instant>,
    /// Generation counter for URL probing; only the latest edit may update the form.
    url_probe_generation: Arc<AtomicU64>,
    /// Result of the probe for the URL currently in the add form (Unknown until probed).
    add_range_support: RangeSupport,
    /// True while an `Action::Add` is in flight: the add dialog stays open until
    /// the engine confirms success (Snapshot) or reports failure (Notice).
    adding: bool,
}

impl ViewState {
    fn ui(&self) -> MainWindow {
        self.window.upgrade().expect("Potik вікно недоступне")
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let window = MainWindow::new().unwrap();

    let settings_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("potik");
    let state_dir = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("potik");

    let settings = Settings::load(&settings_dir).unwrap_or_default();

    window.set_filter(0);
    window.set_set_dir(settings.directory.to_string_lossy().to_string().into());
    window.set_set_connections(settings.connections as i32);
    window.set_set_speed(settings.max_speed_kib as i32);
    window.set_set_ua(settings.default_user_agent.clone().into());
    window.set_set_start_now(settings.start_now);
    window.set_set_auto_resume(settings.auto_resume);

    let (actions, mut events, join) = engine::spawn(state_dir);

    let state = Arc::new(Mutex::new(ViewState {
        window: window.as_weak(),
        actions: actions.clone(),
        settings_dir,
        settings: settings.clone(),
        downloads: Vec::new(),
        filter: Filter::All,
        counts: [0; 5],
        last_progress: HashMap::new(),
        connected: false,
        toast_clear_at: None,
        url_probe_generation: Arc::new(AtomicU64::new(0)),
        add_range_support: RangeSupport::Unknown,
        adding: false,
    }));

    window.show().unwrap();

    // Pump engine events on the UI thread so Slint state stays single-threaded.
    // `slint::Timer` stops when it is dropped, so keep it alive until the event loop ends.
    let pump_state = state.clone();
    let pump_timer = slint::Timer::default();
    pump_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(150),
        move || {
            if let Ok(mut view) = pump_state.lock() {
                pump(&mut view, &mut events);
            }
        },
    );

    let state_cb = state.clone();
    window.on_add_requested(move || {
        if let Ok(mut view) = state_cb.lock() {
            open_add_dialog(&mut view);
        }
    });

    let state_cb = state.clone();
    window.on_settings_requested(move || {
        if let Ok(view) = state_cb.lock() {
            let w = view.ui();
            w.set_set_dir(view.settings.directory.to_string_lossy().to_string().into());
            w.set_set_connections(view.settings.connections as i32);
            w.set_set_speed(view.settings.max_speed_kib as i32);
            w.set_set_ua(view.settings.default_user_agent.clone().into());
            w.set_set_start_now(view.settings.start_now);
            w.set_set_auto_resume(view.settings.auto_resume);
            w.set_set_error("".into());
            w.set_settings_dialog(true);
        }
    });

    let state_cb = state.clone();
    window.on_empty_add_requested(move || {
        if let Ok(mut view) = state_cb.lock() {
            open_add_dialog(&mut view);
        }
    });

    let state_cb = state.clone();
    window.on_filter_changed(move |index: i32| {
        if let Ok(mut view) = state_cb.lock()
            && let Some(filter) = Filter::ITEMS.get(index as usize)
        {
            view.filter = *filter;
            view.ui().set_filter(index);
            render(&mut view);
        }
    });

    let state_cb = state.clone();
    window.on_download_action(move |gid: SharedString| {
        let open_error = if let Ok(view) = state_cb.lock() {
            let item = view.downloads.iter().find(|i| i.gid == gid.as_str());
            let Some(item) = item else { return };
            let mut open_error = None;
            match item.status {
                Status::Active | Status::Waiting => {
                    let _ = view.actions.send(Action::Pause(gid.into()));
                }
                Status::Paused => {
                    let _ = view.actions.send(Action::Resume(gid.into()));
                }
                Status::Verifying => {}
                Status::Error => {
                    if item.requires_login_for_retry() {
                        if let Some(login_window) = view.window.upgrade() {
                            login_window.set_login_host(item.host().into());
                            login_window.set_login_gid(item.gid.clone().into());
                            login_window.set_login_user("".into());
                            login_window.set_login_password("".into());
                            login_window.set_login_error("".into());
                            login_window.set_login_dialog(true);
                        }
                        return;
                    }
                    let _ = view.actions.send(Action::Retry {
                        gid: gid.into(),
                        login: None,
                    });
                }
                Status::Complete => {
                    open_error = open_download(&item.path, false)
                        .err()
                        .map(|e| e.to_string());
                }
                Status::Removed => {}
            }
            open_error
        } else {
            None
        };
        if let Some(error) = open_error
            && let Ok(mut view) = state_cb.lock()
        {
            view.toast_clear_at = Some(Instant::now() + Duration::from_secs(4));
            view.ui()
                .set_toast(format!("Не вдалося відкрити файл. {error}").into());
        }
    });

    let state_cb = state.clone();
    window.on_download_folder(move |gid: SharedString| {
        let open_error = if let Ok(view) = state_cb.lock()
            && let Some(item) = view.downloads.iter().find(|i| i.gid == gid.as_str())
        {
            open_download(&item.path, true).err().map(|e| e.to_string())
        } else {
            None
        };
        if let Some(error) = open_error
            && let Ok(mut view) = state_cb.lock()
        {
            view.toast_clear_at = Some(Instant::now() + Duration::from_secs(4));
            view.ui()
                .set_toast(format!("Не вдалося відкрити папку. {error}").into());
        }
    });

    let state_cb = state.clone();
    window.on_download_remove(move |gid: SharedString| {
        if let Ok(view) = state_cb.lock() {
            let item = view.downloads.iter().find(|i| i.gid == gid.as_str());
            let Some(item) = item else { return };
            if item.status.is_live() {
                view.ui().set_confirm_name(item.file_name().into());
                view.ui().set_confirm_gid(item.gid.clone().into());
                view.ui().set_confirm_dialog(true);
            } else {
                let _ = view.actions.send(Action::Remove(gid.into()));
            }
        }
    });

    let state_cb = state.clone();
    window.on_reconnect_requested(move || {
        if let Ok(view) = state_cb.lock() {
            view.ui().set_show_reconnect(false);
            view.ui().set_footer_status("Підключення…".into());
            let _ = view.actions.send(Action::Reconnect);
        }
    });

    let state_cb = state.clone();
    window.on_add_cancel(move || {
        if let Ok(view) = state_cb.lock() {
            view.ui().set_add_dialog(false);
        }
    });

    let state_cb = state.clone();
    window.on_add_submit(move || {
        let result = if let Ok(view) = state_cb.lock() {
            build_add_spec(&view)
        } else {
            Err("Не вдалося звернутися до стану додатку.".to_string())
        };
        match result {
            Ok(spec) => {
                if let Ok(mut view) = state_cb.lock() {
                    let w = view.ui();
                    let paused = !w.get_add_start_now();
                    let signature = if w.get_add_signature_path().is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(w.get_add_signature_path().to_string()))
                    };
                    view.adding = true;
                    view.ui().set_add_submit_enabled(false);
                    let _ = view.actions.send(Action::Add {
                        spec: Box::new(spec),
                        paused,
                        signature,
                    });
                    // Діалог залишається відкритим під час очікування відповіді рушія:
                    // Snapshot закриє діалог, Notice — покаже помилку у формі (див. pump).
                }
            }
            Err(message) => {
                if let Ok(view) = state_cb.lock() {
                    view.ui().set_add_error(message.into());
                }
            }
        }
    });

    let state_cb = state.clone();
    window.on_add_browse_dir(move || {
        // Блокуючий діалог виконуємо в окремому потоці, щоб UI не глухий.
        let state_cb = state_cb.clone();
        thread::spawn(move || {
            let folder = rfd::FileDialog::new().pick_folder();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(folder) = folder
                    && let Ok(view) = state_cb.lock()
                {
                    view.ui()
                        .set_add_dir(folder.to_string_lossy().to_string().into());
                }
            });
        });
    });

    let state_cb = state.clone();
    window.on_add_browse_signature(move || {
        // Блокуючий діалог виконуємо в окремому потоці, щоб UI не глухий.
        let state_cb = state_cb.clone();
        thread::spawn(move || {
            let path = rfd::FileDialog::new().pick_file();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(path) = path
                    && let Ok(view) = state_cb.lock()
                {
                    view.ui()
                        .set_add_signature_path(path.to_string_lossy().to_string().into());
                }
            });
        });
    });

    let state_cb = state.clone();
    window.on_add_clear_signature(move || {
        if let Ok(view) = state_cb.lock() {
            view.ui().set_add_signature_path("".into());
        }
    });

    let state_cb = state.clone();
    let state_probe = state.clone();
    window.on_add_url_edited(move || {
        if let Ok(mut view) = state_cb.lock() {
            let ui = view.ui();
            let url = ui.get_add_url().trim().to_string();
            let valid = engine::validate_url(&url).is_ok();
            ui.set_add_url_error(if url.is_empty() || valid {
                "".into()
            } else {
                "Дайте дійсну URL".into()
            });
            // Зміна URL скидає результат попереднього probe.
            invalidate_add_probe(&mut view);
            ui.set_add_submit_enabled(view.ui().get_can_add() && valid && !url.is_empty());
            if !valid || url.is_empty() {
                return;
            }
            let http = match probe_http_options(&ui) {
                Ok(http) => http,
                Err(message) => {
                    ui.set_add_url_error(message.into());
                    return;
                }
            };
            let url_for_probe = url;
            schedule_probe(state_probe.clone(), url_for_probe, http);
        }
    });

    let state_cb = state.clone();
    let state_probe = state.clone();
    window.on_add_http_edited(move || {
        if let Ok(mut view) = state_cb.lock() {
            let ui = view.ui();
            let url = ui.get_add_url().trim().to_string();
            // UA/Referer/логін змінили HTTP-параметри: скидаємо результат попереднього probe.
            invalidate_add_probe(&mut view);
            if engine::validate_url(&url).is_ok() && !url.is_empty() {
                let http = match probe_http_options(&ui) {
                    Ok(http) => http,
                    Err(message) => {
                        ui.set_add_url_error(message.into());
                        return;
                    }
                };
                let url_for_probe = url;
                schedule_probe(state_probe.clone(), url_for_probe, http);
            }
        }
    });

    let state_cb = state.clone();
    window.on_add_sha_edited(move || {
        if let Ok(view) = state_cb.lock() {
            let ui = view.ui();
            let error = sha256_value(&ui.get_add_sha256());
            ui.set_add_sha_error(match error {
                Ok(_) => "".into(),
                Err(message) => message.into(),
            });
        }
    });

    let state_cb = state.clone();
    window.on_settings_cancel(move || {
        if let Ok(view) = state_cb.lock() {
            view.ui().set_settings_dialog(false);
        }
    });

    let state_cb = state.clone();
    window.on_settings_submit(move || {
        if let Ok(mut view) = state_cb.lock() {
            let settings = Settings {
                directory: view
                    .ui()
                    .get_set_dir()
                    .parse()
                    .unwrap_or(PathBuf::from(".")),
                connections: view.ui().get_set_connections() as u8,
                max_speed_kib: view.ui().get_set_speed() as u32,
                default_user_agent: view.ui().get_set_ua().trim().to_string(),
                start_now: view.ui().get_set_start_now(),
                auto_resume: view.ui().get_set_auto_resume(),
            };
            match settings.save(&view.settings_dir) {
                Ok(()) => {
                    view.settings = settings;
                    view.ui().set_settings_dialog(false);
                    view.ui()
                        .set_add_dir(view.settings.directory.to_string_lossy().to_string().into());
                }
                Err(error) => {
                    view.ui()
                        .set_set_error(format!("Не вдалося зберегти налаштування. {error}").into());
                }
            }
        }
    });

    let state_cb = state.clone();
    window.on_settings_browse_dir(move || {
        // Блокуючий діалог виконуємо в окремому потоці, щоб UI не глухий.
        let state_cb = state_cb.clone();
        thread::spawn(move || {
            let folder = rfd::FileDialog::new().pick_folder();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(folder) = folder
                    && let Ok(view) = state_cb.lock()
                {
                    view.ui()
                        .set_set_dir(folder.to_string_lossy().to_string().into());
                }
            });
        });
    });

    let state_cb = state.clone();
    window.on_login_cancel(move || {
        if let Ok(view) = state_cb.lock() {
            view.ui().set_login_dialog(false);
        }
    });

    let state_cb = state.clone();
    window.on_login_submit(move || {
        if let Ok(view) = state_cb.lock() {
            let login = crate::probe::Login::optional(
                &view.ui().get_login_user(),
                &view.ui().get_login_password(),
            );
            match login {
                Ok(Some(login)) => {
                    let gid = view.ui().get_login_gid().to_string();
                    view.ui().set_login_dialog(false);
                    drop(view);
                    if let Ok(view) = state_cb.lock() {
                        let _ = view.actions.send(Action::Retry {
                            gid,
                            login: Some(login),
                        });
                    }
                }
                Ok(None) => {
                    view.ui()
                        .set_login_error("Введіть ім’я користувача і пароль.".into());
                }
                Err(error) => {
                    view.ui().set_login_error(error.into());
                }
            }
        }
    });

    let state_cb = state.clone();
    window.on_confirm_cancel(move || {
        if let Ok(view) = state_cb.lock() {
            view.ui().set_confirm_dialog(false);
        }
    });

    let state_cb = state.clone();
    window.on_confirm_remove(move || {
        if let Ok(view) = state_cb.lock() {
            let gid = view.ui().get_confirm_gid().to_string();
            view.ui().set_confirm_dialog(false);
            drop(view);
            if let Ok(view) = state_cb.lock() {
                let _ = view.actions.send(Action::Remove(gid));
            }
        }
    });

    slint::run_event_loop().unwrap();

    drop(pump_timer);
    let _ = actions.send(Action::Shutdown);
    let _ = join.join();
    Ok(())
}

/// Closes the "Add" dialog and resets the form (used after the engine confirmed the add).
fn close_add_dialog(view: &mut ViewState) {
    view.adding = false;
    view.ui().set_add_dialog(false);
    reset_add_form(view);
    let w = view.ui();
    w.set_add_submit_enabled(w.get_can_add());
}

/// Resets every field of the "Add" form except connection/speed/start-now defaults
/// and the prefilled directory, so no stale probe or typed state survives between openings.
fn reset_add_form(view: &mut ViewState) {
    let w = view.ui();
    w.set_add_url("".into());
    w.set_add_name("".into());
    w.set_add_mirrors("".into());
    w.set_add_user_agent(view.settings.default_user_agent.clone().into());
    w.set_add_referer("".into());
    w.set_add_username("".into());
    w.set_add_password("".into());
    w.set_add_sha256("".into());
    w.set_add_signature_path("".into());
    w.set_add_range_length_text("".into());
    w.set_add_resume(false);
    w.set_add_resume_available(false);
    w.set_add_url_error("".into());
    w.set_add_sha_error("".into());
    w.set_add_link_warning("".into());
    w.set_add_range_status("Статус докачування невідомий".into());
    w.set_add_error("".into());
    view.add_range_support = RangeSupport::Unknown;
}

/// Opens the "Add" dialog with defaults taken from `view.settings`.
fn open_add_dialog(view: &mut ViewState) {
    let dir = view.settings.directory.to_string_lossy().to_string();
    let connections = view.settings.connections as i32;
    let speed = view.settings.max_speed_kib as i32;
    let start_now = view.settings.start_now;
    reset_add_form(view);
    let w = view.ui();
    w.set_add_dir(dir.into());
    w.set_add_connections(connections);
    w.set_add_speed(speed);
    w.set_add_start_now(start_now);
    w.set_add_submit_enabled(w.get_can_add());
    w.set_add_dialog(true);
}

/// Invalidates probe-derived form state whenever the URL (or UA/referer/login) changes,
/// so the form never keeps results computed for an older URL.
fn invalidate_add_probe(view: &mut ViewState) {
    let w = view.ui();
    w.set_add_resume_available(false);
    w.set_add_resume(false);
    w.set_add_range_length_text("".into());
    w.set_add_range_status("Статус докачування невідомий".into());
    w.set_add_link_warning("".into());
    view.add_range_support = RangeSupport::Unknown;
    // Дискримінуємо всі запущені probe: їхні результати більше не актуальні.
    view.url_probe_generation.fetch_add(1, Ordering::Relaxed);
}

/// Applies a finished probe to the form and stores its result for `build_add_spec`.
fn apply_probe_result(view: &mut ViewState, check: &crate::probe::LinkCheck) {
    let w = view.ui();
    match check.range_support {
        RangeSupport::Available(length) => {
            w.set_add_resume_available(true);
            w.set_add_range_length_text(length.to_string().into());
            w.set_add_range_status(format!("Підтримка докачування: {}", bytes(length)).into());
            w.set_add_link_warning("".into());
        }
        RangeSupport::Unavailable => {
            w.set_add_resume_available(false);
            w.set_add_resume(false);
            w.set_add_range_length_text("".into());
            w.set_add_range_status("Докачування не підтримується".into());
            w.set_add_link_warning("".into());
        }
        RangeSupport::Unknown => {
            w.set_add_resume_available(false);
            w.set_add_resume(false);
            w.set_add_range_length_text("".into());
            w.set_add_range_status("Статус докачування невідомий".into());
        }
    }
    if check.likely_indirect {
        w.set_add_link_warning(
            "Це ймовірно не пряме посилання, качайте на свій страх і ризик".into(),
        );
    } else {
        w.set_add_link_warning("".into());
    }
    view.add_range_support = check.range_support;
}

/// Starts a debounced probe; results apply only to the latest scheduled probe.
fn schedule_probe(state: Arc<Mutex<ViewState>>, url: String, http: crate::probe::HttpOptions) {
    let probe_state = {
        let Ok(view) = state.lock() else { return };
        view.url_probe_generation.clone()
    };
    let generation = probe_state.fetch_add(1, Ordering::Relaxed);
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        if probe_state.load(Ordering::Relaxed) != generation {
            return;
        }
        let check = crate::probe::check(&url, &http);
        let _ = slint::invoke_from_event_loop(move || {
            let Ok(mut view) = state.lock() else { return };
            if probe_state.load(Ordering::Relaxed) != generation {
                return;
            }
            apply_probe_result(&mut view, &check);
        });
    });
}

fn probe_http_options(window: &MainWindow) -> Result<crate::probe::HttpOptions, String> {
    crate::probe::HttpOptions::new(
        &window.get_add_user_agent(),
        &window.get_add_referer(),
        &window.get_add_username(),
        &window.get_add_password(),
    )
    .map_err(|message| message.to_string())
}

fn build_add_spec(view: &ViewState) -> Result<Spec, String> {
    let w = view.ui();
    let url = w.get_add_url().to_string();
    let name = w.get_add_name().to_string();
    let dir: PathBuf = w.get_add_dir().trim().parse().unwrap_or(PathBuf::from("."));
    let connections = w.get_add_connections() as u8;
    let speed = w.get_add_speed() as u32;
    let mirrors = w.get_add_mirrors().to_string();
    let http = probe_http_options(&w)?;
    let sha = w.get_add_sha256().to_string();

    let mut spec =
        Spec::new(url.trim(), &dir, name.trim(), connections).map_err(|e| e.to_string())?;
    spec = spec
        .with_options(mirrors.trim(), speed, http, view.add_range_support)
        .map_err(|e| e.to_string())?;
    if !sha.trim().is_empty() {
        match sha256_value(sha.trim()) {
            Ok(Some(digest)) => spec.checks.sha256 = Some(digest),
            Ok(None) => {}
            Err(message) => return Err(message.into()),
        }
    }
    if w.get_add_resume() {
        if !w.get_add_resume_available() {
            return Err("Підтримку докачування для цього посилання ще не підтверджено.".into());
        }
        let length = w
            .get_add_range_length_text()
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|length| *length > 0)
            .ok_or("Вкажіть дійсний розмір файлу для докачування.")?;
        spec = spec.resume_existing(length).map_err(|e| e.to_string())?;
    } else {
        spec = spec.with_auto_resume(view.settings.auto_resume);
    }
    Ok(spec)
}

/// Drains engine events and applies them to the Slint view.
fn pump(view: &mut ViewState, events: &mut Receiver<Event>) {
    while let Ok(event) = events.try_recv() {
        match event {
            Event::Snapshot(downloads) => {
                view.connected = true;
                view.downloads = downloads;
                let url = view.ui().get_add_url().trim().to_string();
                view.ui().set_can_add(true);
                view.ui().set_show_reconnect(false);
                view.ui().set_add_submit_enabled(
                    view.connected && !url.is_empty() && engine::validate_url(&url).is_ok(),
                );
                if view.adding {
                    // Додавання підтверджено рушієм: закриваємо діалог і скидаємо форму.
                    close_add_dialog(view);
                }
                render(view);
            }
            Event::Offline(message) => {
                view.connected = false;
                view.toast_clear_at = Some(Instant::now() + Duration::from_secs(4));
                view.ui().set_footer_status(message.clone().into());
                view.ui().set_show_reconnect(true);
                view.ui().set_can_add(false);
                view.ui().set_add_submit_enabled(false);
                view.ui().set_toast(message.into());
            }
            Event::Notice(message) => {
                if view.adding {
                    // Помилка додавання: форма залишається відкритою з помилкою в полі.
                    view.adding = false;
                    view.ui().set_add_error(message.into());
                    let url = view.ui().get_add_url().trim().to_string();
                    view.ui().set_add_submit_enabled(
                        view.ui().get_can_add()
                            && !url.is_empty()
                            && engine::validate_url(&url).is_ok(),
                    );
                } else {
                    view.toast_clear_at = Some(Instant::now() + Duration::from_secs(4));
                    view.ui().set_toast(message.into());
                }
            }
        }
    }
    // Toast зникає автоматично, а не висить до кінця роботи додатка.
    if let Some(clear_at) = view.toast_clear_at
        && Instant::now() >= clear_at
    {
        view.ui().set_toast("".into());
        view.toast_clear_at = None;
    }
    if view.connected {
        render_footer(view);
    }
}

fn render(view: &mut ViewState) {
    let downloads = &view.downloads;
    let filter = view.filter;
    let matching: Vec<&Download> = downloads
        .iter()
        .filter(|item| filter.matches(item.status))
        .collect();

    let mut counts = [0i32; 5];
    for item in downloads {
        for (i, f) in Filter::ITEMS.iter().enumerate() {
            if f.matches(item.status) {
                counts[i] += 1;
            }
        }
    }
    view.counts = counts;

    let connected = view.connected;
    let mut last_progress = std::mem::take(&mut view.last_progress);
    last_progress.retain(|gid, _| downloads.iter().any(|i| i.gid == *gid));
    // Чергові записи черги не відстежуються — вони ніколи не "очікують з'єднання".
    for item in downloads.iter().filter(|i| i.status == Status::Active) {
        let progress = last_progress
            .entry(item.gid.clone())
            .or_insert((item.completed, Instant::now()));
        if progress.0 != item.completed {
            *progress = (item.completed, Instant::now());
        }
    }
    view.last_progress = last_progress;

    view.ui().set_title_all_count(counts[0].to_string().into());
    view.ui()
        .set_title_active_count(counts[1].to_string().into());
    view.ui()
        .set_title_queue_count(counts[2].to_string().into());
    view.ui().set_title_done_count(counts[3].to_string().into());
    view.ui()
        .set_title_errors_count(counts[4].to_string().into());

    let items: Vec<DownloadItem> = matching
        .iter()
        .map(|item| {
            to_item(
                item,
                connected,
                waiting_for_connection(item, &view.last_progress),
            )
        })
        .collect();

    let model = VecModel::default();
    for item in items {
        model.push(item);
    }
    view.ui().set_downloads(Rc::new(model).into());
    let any_empty = matching.is_empty();
    view.ui().set_empty_visible(any_empty);
    view.ui().set_empty_title(filter.empty_title().into());
    view.ui()
        .set_empty_add_visible(any_empty && filter == Filter::All && connected);
    view.ui().set_list_visible(!any_empty);

    render_footer(view);
}

fn render_footer(view: &mut ViewState) {
    let mut speed = 0u64;
    let mut active_count = 0u32;
    let mut stalled_count = 0u32;
    for item in view.downloads.iter().filter(|i| i.status == Status::Active) {
        active_count += 1;
        if item.speed > 0 {
            speed += item.speed;
        } else if let Some((_, since)) = view.last_progress.get(&item.gid)
            && since.elapsed() >= CONNECTION_WAIT
        {
            stalled_count += 1;
        }
    }
    let footer_title = format!("{} · {active_count} / 3", view.filter.title());
    if active_count > 0 && stalled_count == active_count {
        // Всі активні завантаження стоять з нульовою швидкістю — чекаємо з’єднання.
        view.ui().set_footer_status("Очікування з’єднання".into());
        view.ui().set_show_speed(false);
    } else {
        view.ui().set_footer_status(footer_title.into());
        view.ui()
            .set_footer_speed(format!("↓ {}", speed_text(speed)).into());
        view.ui().set_show_speed(active_count > 0 && speed > 0);
    }
}

fn waiting_for_connection(
    item: &Download,
    last_progress: &HashMap<String, (u64, Instant)>,
) -> bool {
    // Чергові записи завжди показують свій бейдж ("У черзі"); "очікування з’єднання" —
    // лише для активних, що стоять з нульовою швидкістю.
    matches!(item.status, Status::Active)
        && item.speed == 0
        && last_progress
            .get(&item.gid)
            .is_some_and(|(_, since)| since.elapsed() >= CONNECTION_WAIT)
}

fn to_item(item: &Download, connected: bool, waiting_for_connection: bool) -> DownloadItem {
    let title = item.file_name();
    let host = item.host();
    let transfer = match (item.status, item.total) {
        (Status::Complete, total) => bytes(total),
        (_, 0) if item.completed > 0 => bytes(item.completed),
        (_, 0) => String::new(),
        (_, total) => format!("{} / {}", bytes(item.completed), bytes(total)),
    };
    let mut details = vec![host.as_str(), transfer.as_str()];
    if let Some(report) = &item.verification {
        details.push(&report.message);
    } else if let Some(error) = &item.error {
        details.push(error);
    }
    let speed = speed_text(item.speed);
    if item.status == Status::Active && !waiting_for_connection {
        details.push(&speed);
    }
    let detail = details
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");

    let (badge, badge_kind) = match item.status {
        Status::Active | Status::Waiting if waiting_for_connection => ("Очікування з’єднання", 2),
        Status::Active => ("Завантаження", 1),
        Status::Waiting => ("У черзі", 2),
        Status::Paused => ("На паузі", 2),
        Status::Verifying => ("Перевіряємо файл", 2),
        Status::Complete => ("Завершено", 3),
        Status::Error if item.verification.is_some() => ("Перевірка не пройдена", 4),
        Status::Error => ("Помилка", 4),
        Status::Removed => unreachable!(),
    };

    let progress_text = if item.total > 0 && item.completed < item.total {
        let percent = item.completed * 100 / item.total;
        let mut text = format!("{}%", percent);
        if item.speed > 0 {
            let remaining = item.total - item.completed;
            let secs = remaining as f64 / item.speed as f64;
            if secs > 0.0 {
                text.push_str(&format!(" · залишилося {}", eta_text(secs.ceil() as u64)));
            }
        }
        Some(text)
    } else {
        None
    };

    let progress = if item.total > 0 {
        (item.completed as f64 / item.total as f64) as f32
    } else if item.status == Status::Active && !waiting_for_connection {
        -1.0
    } else {
        0.0
    };
    let show_progress = item.status.is_live();
    let (action_glyph, action_enabled, show_action) = match item.status {
        Status::Active | Status::Waiting => ("⏸", connected, true),
        Status::Paused => ("▶", connected, true),
        Status::Verifying => ("", false, false),
        Status::Complete => ("✓", true, true),
        Status::Error => ("⟳", connected, true),
        Status::Removed => unreachable!(),
    };
    let show_folder =
        (item.status == Status::Complete || item.verification.is_some()) && !item.path.is_empty();

    DownloadItem {
        gid: item.gid.clone().into(),
        name: title.into(),
        details: detail.into(),
        badge: badge.into(),
        badge_kind,
        progress,
        show_progress,
        progress_text: progress_text.unwrap_or_default().into(),
        action_glyph: action_glyph.into(),
        action_enabled,
        show_action,
        show_folder,
    }
}

fn bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["Б", "КіБ", "МіБ", "ГіБ", "ТіБ"];
    if bytes == 0 {
        return "0 Б".into();
    }
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.1} {}", UNITS[unit])
}

fn speed_text(speed: u64) -> String {
    format!("{}/с", bytes(speed))
}

/// Скільки часу до кінця у зрозумілому вигляді: "5 с", "3 хв 20 с", "2 год 10 хв", "1 д 4 год".
fn eta_text(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let minutes = (secs % 3_600) / 60;
    let seconds = secs % 60;
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{days} д"));
        if hours > 0 {
            parts.push(format!("{hours} год"));
        }
    } else if hours > 0 {
        parts.push(format!("{hours} год"));
        if minutes > 0 {
            parts.push(format!("{minutes} хв"));
        }
    } else if minutes > 0 {
        parts.push(format!("{minutes} хв"));
        if seconds > 0 {
            parts.push(format!("{seconds} с"));
        }
    } else if seconds > 0 {
        parts.push(format!("{seconds} с"));
    } else {
        parts.push("менше хвилини".into());
    }
    parts.join(" ")
}

fn open_download(path: &str, folder: bool) -> io::Result<()> {
    let target = if folder {
        Path::new(path)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        PathBuf::from(path)
    };
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(&target).spawn()?;
    }
    // `explorer.exe` безпечніший за `cmd /C start`: не потребує екранування спецсимволів cmd.
    #[cfg(windows)]
    {
        if folder {
            std::process::Command::new("explorer.exe")
                .arg(&target)
                .spawn()?;
        } else {
            // `/select,` підсвічує сам файл у відкритій теці.
            let path = target.to_string_lossy();
            let select = if path.contains([' ', ',']) {
                format!("/select,\"{path}\"")
            } else {
                format!("/select,{path}")
            };
            std::process::Command::new("explorer.exe")
                .arg(select)
                .spawn()?;
        }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        std::process::Command::new("xdg-open")
            .arg(&target)
            .spawn()?;
    }
    Ok(())
}
