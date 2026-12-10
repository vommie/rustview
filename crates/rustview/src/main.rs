use rustview::app::cli::{Cli, Command};
use rustview::system::SystemDisplayService;
use rustview::system::{app_dirs, single_instance, termination, window_system};
use rustview::ui::{MainWindow, UiBridge, shutdown};
use rustview_core::library::Library;
use rustview_core::settings::memory_budget::BYTES_PER_MB;
use rustview_core::settings::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, MemoryPlan, SettingsManager, SystemMemory};
use rustview_core::thumbnails::ThumbnailManager;
use rustview_core::util::cast::SaturatingAs;
use rustview_core::util::startup_clock;
use slint::{CloseRequestResponse, ComponentHandle};
use std::rc::Rc;
use std::sync::Arc;

/// Work that starts once, after the first rendered frame.
type AfterFirstFrame = Rc<std::cell::RefCell<Option<Box<dyn FnOnce()>>>>;

#[derive(Debug, Clone)]
struct WindowGeometryTracker {
    last_unmaximized_width: u32,
    last_unmaximized_height: u32,
    last_unmaximized_x: Option<i32>,
    last_unmaximized_y: Option<i32>,
    active_monitor_x: i32,
    active_monitor_y: i32,
    is_maximized: bool,
    initialization_settled: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    startup_clock::begin();
    // The launcher's activation token / startup id, taken out of the environment before any thread exists.
    let startup_tokens = rustview::system::activation::StartupTokens::take_from_env();
    let cli = Cli::parse_process_args();
    let data_dir = app_dirs::data_dir();
    let config_dir = app_dirs::config_dir();

    // 1. Standalone Headless CLI API for external tools (e.g. PyCut)
    if let Some(Command::Api { command } | Command::Direct(command)) = cli.command {
        let dirs = rustview_core::cli_api::ApiDirs {
            data_dir: data_dir.clone(),
            config_dir: config_dir.clone(),
        };
        match rustview_core::cli_api::run_cli_api(command, &dirs) {
            Ok(exit_code) => std::process::exit(exit_code),
            Err(e) => {
                eprintln!("API Error: {e}");
                std::process::exit(1);
            }
        }
    }

    // `rustview check`: the checks of Settings > Debug in the terminal
    if let Some(Command::Check) = cli.command {
        std::process::exit(rustview::app::check::run(&data_dir, &config_dir));
    }

    // 2. Standalone CLI Migration Tool (XnViewMP)
    if cli.migrate.xnview_db.is_some() {
        tracing_subscriber::fmt()
            .with_target(false)
            .with_thread_names(false)
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "rustview=info".into()),
            )
            .init();

        match rustview_core::xnviewdb_migrate::run_cli(&cli.migrate, &data_dir, &config_dir) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                eprintln!("Migration Error: {e}");
                std::process::exit(1);
            }
        }
    }

    // One RustView per library: a start that finds one running hands its files over and ends, before logging, Slint or LMDB.
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("/"));
    let (open_paths, refused_args) = single_instance::uris::to_paths(&cli.files, &cwd);
    for (argument, reason) in &refused_args {
        eprintln!("rustview: {}: {reason}", std::path::Path::new(argument).display());
    }
    let claim = single_instance::claim(&data_dir, open_paths, &startup_tokens);
    if let single_instance::Claim::Forwarded(result) = &claim {
        match result {
            Ok(()) => std::process::exit(0),
            Err(reason) => {
                eprintln!("rustview: {reason}");
                std::process::exit(1);
            }
        }
    }

    // 3. Standard GUI Startup with structured logging output: the terminal, the lines in memory (log window, report) and the
    // log files while they are switched on. The level of the settings is applied once they are loaded.
    rustview_core::logging::init_app(rustview_core::logging::LogLevel::default())?;
    // A crash is written into the log (with its backtrace) before the process ends.
    rustview_core::logging::install_panic_hook();

    tracing::info!("Launching RustView with Full Tracing & Persistent State...");
    single_instance::log_claim(&claim);
    if !refused_args.is_empty() {
        tracing::warn!(
            refused = refused_args.len(),
            "[SingleInstance] Arguments that name no local file were skipped"
        );
    }
    startup_clock::mark("Main");

    // Ctrl+C, `kill` and a closed terminal run the same orderly shutdown as the close button (before any thread exists).
    termination::install_signal_handlers();

    // X11 in an X11 session, native Wayland in a Wayland session (XWayland on request): decided before any window exists.
    let window_system = window_system::decide();
    startup_clock::mark("WindowSystem");

    // Diagnostic System, Distro, Kernel, Session, and Monitor info emission (Runs ONLY ONCE at startup)
    SystemDisplayService::log_host_environment();
    startup_clock::mark("Diagnostics");

    std::fs::create_dir_all(&data_dir)?;
    std::fs::create_dir_all(&config_dir)?;

    let db_path = data_dir.join("library.lmdb");
    let cache_path = data_dir.join("thumbnails");

    // Initialize Settings System and live Log Privacy Obscurer
    let settings = SettingsManager::new(&config_dir);
    rustview::system::log_settings::apply(&settings.get().debug);
    startup_clock::mark("Settings");

    // Initialize Core LMDB Storage
    let library = Arc::new(Library::open(&db_path)?);
    startup_clock::mark("Library");

    // Scope the in-memory folder tree snapshot to the configured root (None = empty tree, e.g. first start).
    let configured_root = settings
        .get()
        .general
        .root_folder
        .as_ref()
        .map(|p| rustview_core::library::folders::normalize_path(p));
    tracing::info!(
        has_root = configured_root.is_some(),
        "[FolderTree: Scope] Registering configured root as folder tree scope (no filesystem scan)"
    );
    library.set_folder_tree_root(configured_root);

    // The RAM budget is resolved from the setting and the machine (microseconds of /proc reads, no drive access).
    let memory_plan = MemoryPlan::resolve(settings.get().performance.memory_budget_mb, SystemMemory::read());
    tracing::info!(
        automatic = memory_plan.automatic,
        budget_mb = memory_plan.budget_bytes / BYTES_PER_MB,
        thumbnail_cache_mb = memory_plan.thumbnail_cache_bytes / BYTES_PER_MB,
        usable_ram_mb = memory_plan.system.usable_total_bytes() / BYTES_PER_MB,
        available_ram_mb = memory_plan.system.available_bytes / BYTES_PER_MB,
        "[Memory: Budget] RAM budget resolved"
    );
    rustview::viewer::precache::configure(
        settings.get().viewer.system.preload_pictures().saturating_as::<usize>(),
        memory_plan.picture_cache_bytes.saturating_as::<usize>(),
    );
    if !memory_plan.warnings.is_empty() {
        tracing::warn!(warnings = %memory_plan.warning_text(), "[Memory: Budget] The configured RAM budget is questionable");
    }

    // Initialize SIMD Thumbnail Manager
    let thumbnails = Arc::new(ThumbnailManager::new(
        library.clone(),
        &cache_path,
        memory_plan.thumbnail_cache_bytes.saturating_as::<usize>(),
        settings.get().performance.worker_threads,
    )?);
    startup_clock::mark("Thumbnails");

    // Initialize Slint Window
    // The window system winit opens has to be chosen before the first window is created.
    // Videos are drawn with mpv's OpenGL render API into textures Slint shows (`viewer::video_surface`): Slint must use desktop
    // OpenGL (on its default OpenGL ES 2.0 context mpv drew only black in the lab).
    let renderer = rustview::system::renderer::decide();
    let selector = slint::BackendSelector::new()
        .renderer_name(renderer.slint_name().into())
        .require_opengl();
    window_system::select_backend(selector, window_system).select()?;

    startup_clock::mark("Backend");
    // The look before the first window exists: Settings > Appearance > Theme, then the desktop's scheme once it answers.
    rustview::ui::theme::set_mode(&settings.get().appearance.theme);
    rustview::system::color_scheme::watch(rustview::ui::theme::set_system);
    let main_window = rustview::system::activation::create_main_window(&startup_tokens, MainWindow::new)?;
    rustview::ui::tooltip::install(&main_window);
    startup_clock::mark("MainWindowCreated");
    rustview::ui::multiview::video_host::register(
        &main_window,
        rustview::viewer::video_surface::MAIN_WINDOW,
        MainWindow::set_video_frames,
    );
    rustview::ui::dialog_parent::register_parent(&main_window, rustview::ui::dialog_parent::Role::Main);
    // The restored window state is needed before the first frame: Slint renders it before it maps the window (X11), and the
    // maximized state must be in place at that moment.
    let win_state = settings.get().window;
    let should_maximize = win_state.is_maximized;
    // Native Wayland: no program can read or set its window's place; KWin keeps it for RustView (`system::kwin`). X11 below is
    // unchanged.
    let native_wayland = window_system.window_system() == Some(window_system::WindowSystem::Wayland);
    main_window.set_dims_alone(native_wayland);
    let main_weak_render = main_window.as_weak();
    // Background work that is not needed for the first frame starts after it, so that it does not compete with it for CPU: the
    // folder audit and the monitor diagnostics (subprocesses). Without a rendering notifier it starts at once.
    let audit_db = library.raw_db().clone();
    let after_first_frame: AfterFirstFrame = Rc::new(std::cell::RefCell::new(Some(Box::new(move || {
        rustview_core::library::FolderDiagnostics::spawn_background_audit(audit_db, "startup");
        SystemDisplayService::spawn_monitor_diagnostics();
    }))));
    let after_first_frame_render = after_first_frame.clone();
    if let Err(e) = main_window.window().set_rendering_notifier(move |state, graphics_api| {
        rustview::ui::perf_probe::on_rendering(&state);
        rustview::viewer::video_surface::hosts::on_rendering(
            rustview::viewer::video_surface::MAIN_WINDOW,
            &state,
            graphics_api,
        );
        match state {
            // Called while the window exists but is not mapped yet.
            slint::RenderingState::RenderingSetup => {
                startup_clock::mark("GlReady");
                rustview::system::diagnostics::graphics::capture(graphics_api);
                if should_maximize
                    && let Some(window) = main_weak_render.upgrade()
                    && let Some(xid) = rustview::viewer::get_raw_window_xid(window.window())
                {
                    let written = rustview::viewer::set_x11_initial_maximized(xid);
                    tracing::info!(
                        written,
                        "[WindowState: Init] Maximized state written before the window is mapped"
                    );
                }
            }
            slint::RenderingState::AfterRendering => {
                startup_clock::mark_first_frame();
                // Native Wayland: the objects for dragging files to other programs (once, after the first frame).
                if native_wayland && let Some(window) = main_weak_render.upgrade() {
                    rustview::system::dnd::wayland_source::attach(window.window());
                }
                let pending = after_first_frame_render.borrow_mut().take();
                if let Some(start) = pending {
                    start();
                }
            }
            _ => {}
        }
    }) {
        tracing::debug!(error = %e, "[Startup: Stage] No rendering notifier; the first frame is not logged");
        let pending = after_first_frame.borrow_mut().take();
        if let Some(start) = pending {
            start();
        }
    }

    // Register XDG Desktop Application ID after platform initialization
    if let Err(e) = slint::set_xdg_app_id(rustview_core::util::app_identity::APP_ID) {
        tracing::warn!(error = %e, "[WindowState: Init] Failed to register XDG App ID");
    }

    // Restore Window Size, Position & State on the Target Monitor
    let initial_width = win_state.width.max(MIN_WINDOW_WIDTH);
    let initial_height = win_state.height.max(MIN_WINDOW_HEIGHT);
    // A window that was closed maximized is created with the size it had then: its first frame already has the size the
    // window manager maximizes it to, so nothing is laid out again. Native Wayland: the compositor's first configure already
    // carries the maximized size, and the size the window is created with is the one it gets back when it is restored.
    let (creation_width, creation_height) =
        if should_maximize && !native_wayland && win_state.maximized_width > 0 && win_state.maximized_height > 0 {
            (win_state.maximized_width, win_state.maximized_height)
        } else {
            (initial_width, initial_height)
        };

    // The saved position is only used if it is on the screen (a monitor may have been unplugged). The size of the X screen is
    // enough for that and costs one short connection; the monitor detection starts subprocesses (kscreen-doctor, xrandr) and
    // must not delay the first window. Without an X screen (Wayland) the compositor places the window.
    let target_position = match (win_state.x, win_state.y) {
        _ if native_wayland => None,
        (Some(x), Some(y)) => match rustview::viewer::x11_root_size() {
            Some((width, height))
                if (0..width.saturating_as::<i32>()).contains(&(x + 50))
                    && (0..height.saturating_as::<i32>()).contains(&(y + 50)) =>
            {
                Some((x, y))
            }
            Some(_) => {
                tracing::info!(
                    "[WindowState: Init] The saved window position is outside the screen; the window manager places the window"
                );
                None
            }
            None => Some((x, y)),
        },
        _ => None,
    };

    // Always set size and target position first so the window lands on the correct monitor
    main_window
        .window()
        .set_size(slint::PhysicalSize::new(creation_width, creation_height));

    if let Some((x, y)) = target_position {
        main_window.window().set_position(slint::PhysicalPosition::new(x, y));
    }

    if should_maximize {
        main_window.window().set_maximized(true);
    }

    // Geometry tracker maintaining clean unmaximized dimensions and active monitor coordinates
    let tracker = Arc::new(parking_lot::Mutex::new(WindowGeometryTracker {
        last_unmaximized_width: initial_width,
        last_unmaximized_height: initial_height,
        last_unmaximized_x: target_position.map(|(x, _)| x),
        last_unmaximized_y: target_position.map(|(_, y)| y),
        active_monitor_x: target_position.map_or(0, |(x, _)| x),
        active_monitor_y: target_position.map_or(0, |(_, y)| y),
        is_maximized: should_maximize,
        initialization_settled: false,
    }));

    // Active Window Mount & Maximization Watcher:
    let watcher_timer = Rc::new(slint::Timer::default());
    let watcher_timer_clone = watcher_timer.clone();
    let main_weak_watcher = main_window.as_weak();
    let tracker_watcher = tracker.clone();
    let mut attempts = 0usize;

    watcher_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(40),
        move || {
            attempts += 1;
            let Some(w) = main_weak_watcher.upgrade() else {
                watcher_timer_clone.stop();
                return;
            };

            let win = w.window();
            let xid_opt = rustview::viewer::get_raw_window_xid(win);
            let x11_max = xid_opt.and_then(rustview::viewer::is_x11_window_maximized);
            let cur_size = win.size();

            let is_window_ready = xid_opt.is_some() || cur_size.width > 0;

            // Wayland has no X state to ask: the window counts as maximized once winit says so (the first configure).
            let maximized_now = x11_max.or_else(|| (native_wayland && win.is_maximized()).then_some(true));
            if should_maximize {
                if maximized_now == Some(true) {
                    let mut t = tracker_watcher.lock();
                    t.is_maximized = true;
                    t.initialization_settled = true;
                    watcher_timer_clone.stop();
                    return;
                }

                if is_window_ready && attempts < 30 {
                    win.set_maximized(true);

                    if let Some(xid) = xid_opt {
                        rustview::viewer::force_x11_maximized(xid, true);
                    }
                }
            } else if is_window_ready {
                let mut t = tracker_watcher.lock();
                t.is_maximized = false;
                t.initialization_settled = true;
                watcher_timer_clone.stop();
                return;
            }

            if attempts >= 35 {
                let mut t = tracker_watcher.lock();
                t.initialization_settled = true;
                watcher_timer_clone.stop();
            }
        },
    );

    // Continuous runtime window state tracker: accurately tracks monitor position and dimensions.
    // NOTE: Does NOT call display detection or target resolution in the loop, completely preventing CPU and log spam.
    let runtime_tracker_timer = slint::Timer::default();
    let main_weak_tracker = main_window.as_weak();
    let tracker_runtime = tracker.clone();

    runtime_tracker_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(350),
        move || {
            let Some(w) = main_weak_tracker.upgrade() else {
                return;
            };
            let win = w.window();

            // A termination signal is handled like a click on the close button of the window.
            if let Some(signum) = termination::received_signal()
                && !shutdown::is_started()
            {
                tracing::info!(
                    signal = termination::signal_name(signum),
                    "[Shutdown: Signal] Termination signal received; closing the application in order"
                );
                if let Err(e) = win.dispatch_event_with_result(slint::platform::WindowEvent::CloseRequested) {
                    tracing::error!(error = %e, "[Shutdown: Signal] The close request could not be delivered");
                    termination::exit_now(termination::EXIT_SHUTDOWN_TIMEOUT);
                }
                return;
            }

            let mut t = tracker_runtime.lock();
            if !t.initialization_settled {
                return;
            }

            let slint_max = win.is_maximized();
            let xid_opt = rustview::viewer::get_raw_window_xid(win);
            let x11_max = xid_opt.and_then(rustview::viewer::is_x11_window_maximized);
            let is_max = x11_max.unwrap_or(slint_max);

            let cur_size = win.size();
            let cur_pos = win.position();

            t.is_maximized = is_max;
            t.active_monitor_x = cur_pos.x;
            t.active_monitor_y = cur_pos.y;

            if !is_max && cur_size.width >= MIN_WINDOW_WIDTH && cur_size.height >= MIN_WINDOW_HEIGHT {
                t.last_unmaximized_width = cur_size.width;
                t.last_unmaximized_height = cur_size.height;
                t.last_unmaximized_x = Some(cur_pos.x);
                t.last_unmaximized_y = Some(cur_pos.y);
            } else if is_max {
                // When maximized, keep unmaximized anchor aligned with the active monitor so unmaximizing never jumps displays
                if let Some(lux) = t.last_unmaximized_x {
                    let on_active_display = (lux - cur_pos.x).abs() < 1920;
                    if !on_active_display {
                        t.last_unmaximized_x = Some(cur_pos.x + 60);
                        t.last_unmaximized_y = Some(cur_pos.y + 60);
                    }
                }
            }
        },
    );

    // Wire UI Bridge
    let (probe_library, probe_thumbnails) = (library.clone(), thumbnails.clone());
    let bridge = Rc::new(UiBridge::new(
        main_window.clone_strong(),
        library,
        thumbnails,
        settings.clone(),
        &data_dir,
    ));
    // Records other programs change (`rustview api regenerate-thumbnail`) show at once (`ui::external_changes`).
    rustview::ui::external_changes::ExternalChanges {
        window: main_window.as_weak(),
        library: probe_library.clone(),
        thumbnails: probe_thumbnails.clone(),
        state: bridge.state().clone(),
        tab_manager: bridge.tab_manager().clone(),
    }
    .start(&data_dir);
    // Developer probe: runs only when its environment variable names a plan.
    if let Err(reason) = rustview::ui::perf_probe::start_if_requested(rustview::ui::perf_probe::Context {
        window: main_window.as_weak(),
        library: probe_library,
        thumbnails: probe_thumbnails,
        settings: settings.clone(),
        state: bridge.state().clone(),
    }) {
        tracing::error!(reason, "[PerfProbe] The run cannot start");
        return Err(reason.into());
    }

    // Close request (title bar, Alt+F4, termination signal): persist the window state, then shut everything down in order.
    let settings_at_quit = settings.clone();
    let main_weak_close = main_window.as_weak();
    let bridge_weak = Rc::downgrade(&bridge);
    main_window.window().on_close_requested(move || {
        if !shutdown::begin() {
            return CloseRequestResponse::HideWindow;
        }
        if let Some(w) = main_weak_close.upgrade() {
            persist_window_geometry(&w, &tracker, &settings, native_wayland);
        }
        if let Some(bridge) = bridge_weak.upgrade() {
            bridge.shutdown();
        }
        if let Err(e) = slint::quit_event_loop() {
            tracing::warn!(error = %e, "[Shutdown: EventLoop] The event loop could not be asked to quit");
        }
        CloseRequestResponse::HideWindow
    });

    // Files of this start's command line and of every later start are opened from here on (`ui::system_open`).
    rustview::ui::system_open::install(bridge.system_open());

    tracing::info!("RustView UI & Storage Engine Ready.");
    startup_clock::mark("BridgeReady");

    // Wayland under KWin: KWin reports the window's moves, and at quit a window rule opens it there next time.
    rustview::system::kwin::start(
        native_wayland,
        app_dirs::runtime_dir(),
        win_state.wayland_x.zip(win_state.wayland_y),
    );

    startup_clock::mark("EventLoop");
    let result = main_window.run();

    if shutdown::begin() {
        tracing::warn!("[Shutdown: EventLoop] The event loop ended without a close request; shutting down now");
        bridge.shutdown();
    }
    let saved = settings_at_quit.get().window;
    rustview::system::kwin::finish(saved.wayland_x.zip(saved.wayland_y));
    match &result {
        Ok(()) => tracing::info!("[RustView: Shutdown] Event loop finished. Application exiting cleanly."),
        Err(error) => tracing::error!(%error, "[RustView: Shutdown] The event loop failed"),
    }
    rustview_core::logging::finish();
    result?;
    Ok(())
}

/// Persists the geometry and the monitor of the main window (called when the window is asked to close).
fn persist_window_geometry(
    w: &MainWindow,
    tracker: &parking_lot::Mutex<WindowGeometryTracker>,
    settings: &SettingsManager,
    native_wayland: bool,
) {
    if native_wayland {
        persist_wayland_window_state(w, tracker, settings);
        return;
    }
    let win = w.window();
    let slint_max = win.is_maximized();
    let xid_opt = rustview::viewer::get_raw_window_xid(win);
    let x11_max = xid_opt.and_then(rustview::viewer::is_x11_window_maximized);
    let cur_size = win.size();
    let cur_pos = win.position();

    let t = tracker.lock();
    let is_max = x11_max.unwrap_or(false) || slint_max || t.is_maximized;

    let final_width = if !is_max && cur_size.width >= MIN_WINDOW_WIDTH {
        cur_size.width
    } else {
        t.last_unmaximized_width
    };

    let final_height = if !is_max && cur_size.height >= MIN_WINDOW_HEIGHT {
        cur_size.height
    } else {
        t.last_unmaximized_height
    };

    let (final_x, final_y) = if is_max {
        // If maximized, persist the target screen's anchor position
        let anchor_x = t.last_unmaximized_x.unwrap_or(t.active_monitor_x + 60);
        let anchor_y = t.last_unmaximized_y.unwrap_or(t.active_monitor_y + 60);
        (Some(anchor_x), Some(anchor_y))
    } else {
        (
            t.last_unmaximized_x.or(Some(cur_pos.x)),
            t.last_unmaximized_y.or(Some(cur_pos.y)),
        )
    };

    let mut current_settings = settings.get();
    current_settings.window.is_maximized = is_max;
    if is_max && cur_size.width >= MIN_WINDOW_WIDTH && cur_size.height >= MIN_WINDOW_HEIGHT {
        current_settings.window.maximized_width = cur_size.width;
        current_settings.window.maximized_height = cur_size.height;
    }
    current_settings.window.width = final_width;
    current_settings.window.height = final_height;
    current_settings.window.x = final_x;
    current_settings.window.y = final_y;
    settings.save_quiet(&current_settings);

    tracing::info!(
        is_max,
        saved_x = ?final_x,
        saved_y = ?final_y,
        saved_size = format!("{}x{}", final_width, final_height),
        active_screen_x = t.active_monitor_x,
        "[Shutdown: WindowState] Persisted window geometry and monitor anchor cleanly"
    );
}

/// Native Wayland: the size and the maximized state come from winit, the place from `KWin` (`system::kwin`; frame coordinates,
/// kept in `wayland_x`/`wayland_y`). The X11 place (`x`/`y`) is left as the last X11 run saved it: Wayland reports no place to
/// winit, so `position()` would overwrite it with 0,0.
fn persist_wayland_window_state(
    w: &MainWindow,
    tracker: &parking_lot::Mutex<WindowGeometryTracker>,
    settings: &SettingsManager,
) {
    let win = w.window();
    let cur_size = win.size();
    let t = tracker.lock();
    let is_max = win.is_maximized() || (!t.initialization_settled && t.is_maximized);
    let normal_size = !is_max && cur_size.width >= MIN_WINDOW_WIDTH && cur_size.height >= MIN_WINDOW_HEIGHT;

    let mut current_settings = settings.get();
    let window = &mut current_settings.window;
    window.is_maximized = is_max;
    if is_max && cur_size.width >= MIN_WINDOW_WIDTH && cur_size.height >= MIN_WINDOW_HEIGHT {
        window.maximized_width = cur_size.width;
        window.maximized_height = cur_size.height;
    }
    window.width = if normal_size {
        cur_size.width
    } else {
        t.last_unmaximized_width
    };
    window.height = if normal_size {
        cur_size.height
    } else {
        t.last_unmaximized_height
    };
    if let Some((x, y)) = rustview::system::kwin::reported() {
        window.wayland_x = Some(x);
        window.wayland_y = Some(y);
    }
    let saved = window.clone();
    settings.save_quiet(&current_settings);

    tracing::info!(
        is_max,
        place = ?saved.wayland_x.zip(saved.wayland_y),
        saved_size = format!("{}x{}", saved.width, saved.height),
        "[Shutdown: WindowState] Persisted the window state (native Wayland)"
    );
}
