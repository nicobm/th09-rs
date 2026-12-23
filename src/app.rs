//! Wayland window and message loop (winit) for the TH09 port.
//!
//! The app loads the real `th09.dat` ANM resources, drives the translated
//! title screen state machine (start menu and options), and mirrors its
//! audio events to the pure-Rust `oxisound-pulse` mixer.

use crate::audio::audio::{Audio, AudioConfig};
use crate::core::ending::{Ending, EndingAnmHost, EndingEvent};
use crate::core::spriteengine::SpriteEngine;
use crate::core::ascii::ASCII_ANM_SLOT;
use crate::core::gamemanager::session::Session;
use crate::core::gamemanager::GameManager;
use crate::core::gamemanager::gameplay::{Gameplay, ReplaySaveSnapshot};
use crate::core::screeneffect::{ScreenEffectKind, ScreenEffectManager};
use crate::core::mainmenu::{
    RESULT_TEXT_ANM_SLOT, TEXT_ANM_SLOT, TITLE_ANM_SLOT,
    TITLE_SCREEN_RESULT_NAME_ENTRY, MainMenuEvent, MainMenu,
};
use crate::formats::cfg::GameConfig;
use crate::formats::replay::Replay;
use crate::formats::score::{ScoreData, ScoreRecord};
use crate::out::drawlist::{Recorder, Renderer as _};
use crate::pacer::{Pacer, Tick};
use crate::platform::game_window::{
    CursorState, GameWindow, WindowFrameMetrics, WM_ACTIVATEAPP, WM_CLOSE,
    activate_game_window, check_for_running_game_instance, create_game_window,
};
use crate::platform::{AppHost, Storage};
use crate::render::gfx::Gfx;
use crate::settings::{InputScript, Settings};
use crate::sources::GameData;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

pub const WINDOW_TITLE: &str = "東方花映塚　～ Phantasmagoria of Flower View.";
/// Default windowed-mode window size requested when leaving fullscreen.
pub const DEFAULT_WINDOWED_WIDTH: u32 = 1024;
pub const DEFAULT_WINDOWED_HEIGHT: u32 = 768;
const SPIN: std::time::Duration = std::time::Duration::from_micros(1500);

struct Running {
    window: Arc<Window>,
    fullscreen: bool,
    data: GameData,
    session: Session,
    host: AppHost,
    audio: Audio,
    gfx: Gfx,
    rec: Recorder,
    pacer: Pacer,
    headless: bool,
    fast_frames: bool,
    settings: Settings,
    wake: Option<Instant>,
    manager: SpriteEngine,
    title: MainMenu,
    input_script: Option<InputScript>,
    title_effects: ScreenEffectManager,
    window_state: GameWindow,
    window_flags: u32,
    window_cursor: CursorState,
    /// Remaining frames allowed to keep re-asserting the windowed 1024x768
    /// size. Wayland ignores inner-size requests while the last configure is
    /// still fullscreen/maximized, winit updates its cached size optimistically,
    /// and CSD borders only enter the constraints after the unfullscreen
    /// configure updates the frame state; keep re-applying for the whole
    /// window rather than trusting the first optimistic Resized event.
    windowed_resize_frames: u16,
    /// COSMIC marks floating windows tiled and keeps their first size; create
    /// a fresh fixed 1024x768 window on the first fullscreen -> windowed
    /// switch instead of asking the compositor to resize the existing one.
    pending_windowed_recreate: bool,
    /// True after that fresh windowed window exists; later fullscreen toggles
    /// reuse it so COSMIC restores the same user position and size.
    cosmic_windowed_ready: bool,
    gameplay: Option<Gameplay>,
    ending: Option<Ending>,
    pending_replay: Option<ReplaySaveSnapshot>,
    pending_result: Option<(ScoreRecord, GameManager)>,
}

enum Shell {
    Loading,
    Running(Box<Running>),
}

enum UserEvent {
    Ready(Box<Running>),
    Failed { msg: String },
}

struct DesktopApp {
    shell: Shell,
    window: Option<Arc<Window>>,
    step: Option<std::pin::Pin<Box<dyn std::future::Future<Output = UserEvent>>>>,
    setup: Settings,
    game_dir: PathBuf,
    alt: bool,
    fullscreen: bool,
}

async fn load(
    dir: PathBuf,
    window: Arc<Window>,
    display: winit::event_loop::OwnedDisplayHandle,
    settings: Settings,
) -> anyhow::Result<Box<Running>> {
    let data = GameData::open(&dir).map_err(anyhow::Error::msg)?;
    let mut config = data
        .read_save("th09.cfg")
        .and_then(|b| GameConfig::from_bytes(&b))
        .unwrap_or_else(|| {
            let mut c = GameConfig::initialize();
            c.set_music_mode_for_bgm(data.has_bgm_dat());
            c
        });
    if config.version != crate::formats::cfg::VERSION {
        config = GameConfig::initialize();
    }
    // Launch is always fullscreen; windowed mode is an in-session toggle with
    // the fixed default window size.
    force_launch_fullscreen(&mut config);
    let score = data
        .read_save("score.dat")
        .and_then(|b| ScoreData::parse(&b).ok())
        .unwrap_or_default();
    let boot_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64) as u32;
    let seed = settings.seed.unwrap_or(boot_ms as u16);
    let mut session = Session::new(config, score, seed);

    let mut audio = Audio::new(AudioConfig {
        no_audio: settings.no_audio,
    });
    audio.init_bgm(&data.archive, data.bgm_path.clone());
    audio.load_se(&data.archive);
    audio.set_volumes(session.config.music_volume, session.config.sfx_volume);
    audio.ensure_started();
    session.bgm_tracks = audio.bgm_track_count();

    let mut rec = Recorder::new();
    let mut manager = SpriteEngine::new();
    manager.setup_vertex_buffer();
    for (slot, path) in [
        (TEXT_ANM_SLOT, "text.anm"),
        (ASCII_ANM_SLOT, "ascii.anm"),
        (TITLE_ANM_SLOT, "title01.anm"),
        (RESULT_TEXT_ANM_SLOT, "resulttext.anm"),
    ] {
        let bytes = data.read(path).map_err(anyhow::Error::msg)?;
        manager
            .load_anm(slot, path, &bytes, &data.archive, &mut rec)
            .map_err(|e| anyhow::anyhow!("load {path}: {e:#}"))?;
    }
    let title_bytes = data.read("title/title00.png").map_err(anyhow::Error::msg)?;
    manager
        .load_surface(0, "title/title00.png", &title_bytes, &mut rec)
        .map_err(|e| anyhow::anyhow!("load title surface: {e:#}"))?;
    let mut title = MainMenu::new();
    title.loading_thread(&mut manager, &mut session.rng);
    title.loaded_surface = Some("title/title00.png");
    match data.read("sprt/musiccmt.txt") {
        Ok(bytes) => {
            let count = title.load_music_comments(&bytes);
            log::info!("music room: {count} track descriptors");
        }
        Err(e) => log::warn!("sprt/musiccmt.txt: {e}"),
    }

    title.set_replay_slots(load_replay_slots(&data.dir));
    let input_script = settings.input.as_deref().and_then(|s| {
        let parsed = InputScript::parse(s);
        if parsed.is_none() {
            log::warn!("TH09_INPUT={s}: invalid scripted input; ignored");
        }
        parsed
    });
    let mut gfx = Gfx::new(window.clone(), display).await?;
    gfx.set_font(settings.font.as_deref());
    gfx.set_fast_frames(settings.fast_frames);

    let mut title_effects = ScreenEffectManager::new();
    title_effects.start_effect(
        ScreenEffectKind::FullFadeIn,
        70,
        0x00FF_FFFF,
        0,
        0,
        35,
        2,
    );
    let (mut window_state, _, _, _) =
        create_game_window(Some(1), false, WindowFrameMetrics::default());
    window_state.init_performance_frequency();
    let headless = settings.headless;
    Ok(Box::new(Running {
        window,
        fullscreen: true,
        data,
        session,
        host: AppHost::new(Storage::new(settings.save_dir.clone())),
        audio,
        gfx,
        rec,
        pacer: Pacer::new(if settings.fast_frames { 1 } else { settings.turbo }),
        headless,
        fast_frames: settings.fast_frames,
        settings,
        wake: None,
        manager,
        title,
        input_script,
        title_effects,
        window_state,
        window_flags: 0,
        window_cursor: CursorState {
            visible: true,
            arrow: true,
        },
        windowed_resize_frames: 0,
        pending_windowed_recreate: false,
        cosmic_windowed_ready: false,
        gameplay: None,
        ending: None,
        pending_replay: None,
        pending_result: None,
    }))
}

impl ApplicationHandler<UserEvent> for DesktopApp {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(
            el.create_window(window_attrs(self.setup.headless, self.fullscreen))
                .expect("create Wayland window"),
        );
        activate_game_window(&window);
        self.window = Some(window.clone());
        let display = el.owned_display_handle();
        let dir = self.game_dir.clone();
        let settings = self.setup.clone();
        let fut = async move {
            match load(dir, window, display, settings).await {
                Ok(r) => UserEvent::Ready(r),
                Err(e) => UserEvent::Failed {
                    msg: format!("{e:#}"),
                },
            }
        };
        self.step = Some(Box::pin(fut));
        self.poll_step(el);
    }

    fn user_event(&mut self, el: &ActiveEventLoop, ev: UserEvent) {
        match ev {
            UserEvent::Ready(mut r) => {
                let fullscreen = !r.headless;
                if !r.headless {
                    apply_window_mode(&r.window, fullscreen);
                }
                r.fullscreen = fullscreen;
                self.fullscreen = fullscreen;
                r.pacer.start(Instant::now());
                self.shell = Shell::Running(r);
                if let Shell::Running(r) = &self.shell
                    && r.fast_frames
                {
                    el.set_control_flow(ControlFlow::Poll);
                } else {
                    self.window().request_redraw();
                }
            }
            UserEvent::Failed { msg } => {
                log::error!("startup failed: {msg}");
                eprintln!("th09: startup failed: {msg}");
                el.exit();
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.step.is_some() {
            self.poll_step(el);
            return;
        }
        if let Shell::Running(r) = &mut self.shell {
            if r.fast_frames {
                for _ in 0..64 {
                    match frame(r) {
                        Frame::Continue => {}
                        Frame::Exit => {
                            save_on_exit(r);
                            el.exit();
                            return;
                        }
                    }
                }
                el.set_control_flow(ControlFlow::Poll);
                return;
            }
            let due = r.wake.is_some_and(|t| t <= Instant::now());
            if due {
                r.wake = None;
            }
            let flow = r.wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
            if due {
                self.window().request_redraw();
            }
            el.set_control_flow(flow);
            return;
        }
        el.set_control_flow(ControlFlow::Wait);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, window_id: WindowId, ev: WindowEvent) {
        if self
            .window
            .as_ref()
            .is_some_and(|window| window.id() != window_id)
        {
            return;
        }
        if let WindowEvent::ModifiersChanged(m) = &ev {
            self.alt = m.state().alt_key();
        }
        if let WindowEvent::KeyboardInput { event, .. } = &ev
            && event.state == ElementState::Pressed
            && is_fullscreen_key(self.alt, event.physical_key)
        {
            if !event.repeat {
                let current = match &self.shell {
                    Shell::Running(r) => r.fullscreen,
                    Shell::Loading => self.fullscreen,
                };
                self.apply_fullscreen_mode(!current);
                self.flush_pending_window_change(el);
            }
            return;
        }
        if let WindowEvent::Focused(false) = &ev {
            self.alt = false;
        }
        let win = self.window.clone();
        match &mut self.shell {
            Shell::Loading => {
                if matches!(ev, WindowEvent::CloseRequested) {
                    el.exit();
                }
            }
            Shell::Running(r) => {
                if let Some(window) = win {
                    game_event(el, r, &window, &ev);
                }
            }
        }
        self.flush_pending_window_change(el);
    }
}

impl DesktopApp {
    fn window(&self) -> &Arc<Window> {
        self.window.as_ref().expect("window")
    }

    fn poll_step(&mut self, el: &ActiveEventLoop) {
        let Some(mut fut) = self.step.take() else {
            return;
        };
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match fut.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(ev) => {
                el.set_control_flow(ControlFlow::Wait);
                self.user_event(el, ev);
            }
            std::task::Poll::Pending => {
                self.step = Some(fut);
                el.set_control_flow(ControlFlow::Poll);
            }
        }
    }

    fn apply_fullscreen_mode(&mut self, on: bool) {
        self.fullscreen = on;
        if let Shell::Running(r) = &mut self.shell {
            if is_cosmic_desktop() && !r.headless {
                if !on && !r.cosmic_windowed_ready {
                    r.pending_windowed_recreate = true;
                    return;
                }
                r.fullscreen = on;
                r.windowed_resize_frames = 0;
                apply_cosmic_window_mode(self.window(), on);
                return;
            }
            r.fullscreen = on;
            r.windowed_resize_frames = if on { 0 } else { 180 };
        }
        apply_window_mode(self.window(), on);
    }

    fn flush_pending_window_change(&mut self, el: &ActiveEventLoop) {
        let Shell::Running(r) = &mut self.shell else {
            return;
        };
        if !r.pending_windowed_recreate || r.headless {
            return;
        }
        r.pending_windowed_recreate = false;
        let new_window = Arc::new(
            el.create_window(window_attrs(false, false))
                .expect("create windowed Wayland window"),
        );
        activate_game_window(&new_window);
        if let Err(e) = r.gfx.replace_window(new_window.clone()) {
            log::error!("windowed surface: {e:#}");
        }
        r.window = new_window.clone();
        self.window = Some(new_window.clone());
        r.fullscreen = false;
        r.cosmic_windowed_ready = true;
        r.windowed_resize_frames = 0;
        r.wake = Some(Instant::now());
        log::debug!(
            "window mode: fullscreen=false inner={}x{} (recreated window)",
            new_window.inner_size().width,
            new_window.inner_size().height
        );
        new_window.request_redraw();
    }
}

enum Frame {
    Continue,
    Exit,
}

fn save_on_exit(r: &mut Running) {
    if r.settings.save_dir.is_none() || r.settings.input.is_some() {
        return;
    }
    let cfg = r.session.config.to_bytes();
    if let Err(e) = r.data.write_save("th09.cfg", &cfg) {
        log::warn!("th09.cfg: {e}");
    }
}

fn frame(r: &mut Running) -> Frame {
    let now = Instant::now();
    r.wake = None;
    let per_draw = match r.pacer.poll(now) {
        Tick::Run(n) => n,
        Tick::Wait(left) => {
            let deadline = r.pacer.next_deadline();
            if deadline > now + SPIN {
                r.wake = Some(deadline - SPIN);
                return Frame::Continue;
            }
            std::thread::sleep(std::time::Duration::from_secs_f64(left.min(0.001)));
            r.window.request_redraw();
            return Frame::Continue;
        }
    };
    for _ in 0..per_draw {
        let mut raw = r.host.poll_input();
        if let Some(script) = &r.input_script {
            raw.keys |= script.keys_at(r.session.frame);
        }
        r.session.begin_frame(&raw);
        if r.ending.is_some() {
            r.session.capture_history();
            update_ending(r);
            continue;
        }
        if r.gameplay.is_some() {
            match update_gameplay(r) {
                GameplayStep::Continue => {}
                GameplayStep::ExitToTitle => reset_to_title(r, false),
                GameplayStep::ExitToResult => reset_to_title(r, true),
                GameplayStep::ExitToNextStage => start_next_stage(r),
                GameplayStep::ExitToEnding => start_ending(r),
                GameplayStep::ExitToFreshStage => start_fresh_stage(r),
            }
            continue;
        }
        r.title_effects.on_update(&r.title.gm, &mut r.session.rng);
        let mut events = Vec::new();
        {
            let Session {
                config,
                score,
                rng,
                inputs,
                ..
            } = &mut r.session;
            r.title.on_update(
                &mut r.manager,
                inputs,
                config,
                score,
                rng,
                &mut r.rec,
                [raw.pads[0].buttons, raw.pads[1].buttons],
                &mut events,
            );
        }
        for ev in events {
            match ev {
                MainMenuEvent::PlaySe { id, pan } => r.audio.play_sound_now(id, pan, None),
                MainMenuEvent::PlayMusic(id) => {
                    if r.session.config.music_mode == 1 {
                        r.audio.play_music_id(id);
                    } else if r.session.config.music_mode == 2 {
                        r.audio.play_midi_id(id);
                    }
                }
                MainMenuEvent::StopMusic => r.audio.stop_bgm(),
                MainMenuEvent::LoadSurface(name) => match r.data.read(name) {
                    Ok(bytes) => {
                        if let Err(e) = r.manager.load_surface(0, name, &bytes, &mut r.rec) {
                            log::warn!("surface {name}: {e:#}");
                        }
                    }
                    Err(e) => log::warn!("surface {name}: {e}"),
                },
                MainMenuEvent::VolumesChanged { bgm, sfx } => r.audio.set_volumes(bgm, sfx),
                MainMenuEvent::FullscreenChanged(fullscreen) => {
                    if !r.headless {
                        if is_cosmic_desktop() {
                            if !fullscreen && !r.cosmic_windowed_ready {
                                r.pending_windowed_recreate = true;
                            } else {
                                r.fullscreen = fullscreen;
                                r.windowed_resize_frames = 0;
                                apply_cosmic_window_mode(&r.window, fullscreen);
                            }
                        } else {
                            r.fullscreen = fullscreen;
                            r.windowed_resize_frames = if fullscreen { 0 } else { 180 };
                            apply_window_mode(&r.window, fullscreen);
                        }
                    }
                }
                MainMenuEvent::PlayAudio(path) => {
                    let stem = path.rsplit_once('.').map_or(path.as_str(), |(s, _)| s);
                    let base = stem.rsplit(['/', '\\']).next().unwrap_or(stem);
                    if r.session.config.music_mode == 2 {
                        r.audio.play_midi_name(&format!("{base}.mid"));
                    } else {
                        let wav = format!("{base}.wav");
                        r.audio.play_bgm_by_name(&wav);
                    }
                }
                MainMenuEvent::PauseMusic(paused) => r.audio.pause_bgm(paused),
                MainMenuEvent::FadeOutMusic => {
                    if r.session.config.music_mode == 2 {
                        r.audio.fade_out_midi(20_000);
                    } else {
                        r.audio.fade_out_bgm(20.0);
                    }
                }
                MainMenuEvent::SaveScore(bytes) => {
                    if let Err(e) = r.data.write_save("score.dat", &bytes) {
                        log::warn!("score.dat: {e}");
                    }
                }
                MainMenuEvent::SaveReplay { path, name } => {
                    save_pending_replay(r, &path, &name);
                }
                MainMenuEvent::ReloadReplays => {
                    r.title.set_replay_slots(load_replay_slots(&r.data.dir));
                }
                MainMenuEvent::StartGame(info) => {
                    log::info!("title requested game start: {info:?}");
                    if let Err(e) = start_gameplay(r, *info) {
                        log::error!("cannot start gameplay: {e:#}");
                        eprintln!("th09: cannot start gameplay: {e:#}");
                    }
                }
                MainMenuEvent::Quit => return Frame::Exit,
            }
        }
        // History Update clears the live repeatOutput like the native
        // CaptureFrameSyncState; it must run after the title consumed it.
        r.session.capture_history();
    }
    let want = default_windowed_size();
    if r.windowed_resize_frames > 0 && !r.fullscreen {
        if r.windowed_resize_frames.is_multiple_of(15) {
            // Re-assert constraints as well as the size request for the whole
            // window: some compositors still have the window
            // maximized/fullscreen for several configure rounds and ignore a
            // bare request, and client-side-decoration borders are only
            // added after the frame state sees the unfullscreen configure.
            apply_windowed_constraints(&r.window);
            let _ = r.window.request_inner_size(want);
        }
        r.windowed_resize_frames -= 1;
        if r.windowed_resize_frames == 0 {
            let actual = r.window.inner_size();
            if actual != want {
                log::warn!(
                    "windowed mode size {}x{} differs from requested {}x{}",
                    actual.width,
                    actual.height,
                    want.width,
                    want.height
                );
            }
        }
    } else if r.fullscreen {
        r.windowed_resize_frames = 0;
    }
    // Fill the 1024x768 windowed surface; when the user maximizes that
    // window, preserve 4:3 with side pillarbox bars like fullscreen.
    r.gfx.set_fill_target(!r.fullscreen && !r.window.is_maximized());
    let size = r.window.inner_size();
    r.gfx.resize(size.width, size.height);
    let capture = r
        .settings
        .shot
        .is_some_and(|frame| r.session.frame >= frame);
    if let Some(ending) = r.ending.as_mut() {
        let mut host = EndingAnmHost {
            anm: &mut r.manager,
            archive: &r.data.archive,
            rec: &mut r.rec,
            rng: &mut r.session.rng,
        };
        ending.on_draw(&mut host);
    } else if let Some(gameplay) = r.gameplay.as_mut() {
        gameplay.draw(&mut r.rec);
    } else {
        r.title.on_draw(&r.manager, &r.session.score, &mut r.rec);
        r.title_effects.on_draw(&mut r.rec);
    }
    if capture {
        let image = r.gfx.capture(&mut r.rec, None);
        let path = r
            .settings
            .shot_path
            .clone()
            .unwrap_or_else(|| std::path::PathBuf::from("/tmp/th09_shot.png"));
        match image.save(&path) {
            Ok(()) => log::info!("screenshot written to {}", path.display()),
            Err(e) => log::error!("cannot save {}: {e}", path.display()),
        }
        return Frame::Exit;
    }
    r.rec.present();
    r.gfx.submit(&mut r.rec);
    if !r.fast_frames {
        r.window.request_redraw();
    }
    Frame::Continue
}

fn game_event(el: &ActiveEventLoop, r: &mut Running, window: &Arc<Window>, ev: &WindowEvent) {
    match ev {
        &WindowEvent::CloseRequested => {
            let _ = r.window_state.handle_message(
                WM_CLOSE,
                0,
                0,
                false,
                &mut r.window_flags,
                &mut r.window_cursor,
                None,
            );
            save_on_exit(r);
            el.exit();
        }
        &WindowEvent::Resized(s) => {
            log::debug!("window resized to {}x{}", s.width, s.height);
            r.gfx.resize(s.width, s.height);
            r.wake = Some(Instant::now());
            window.request_redraw();
        }
        &WindowEvent::Occluded(false) => {
            r.wake = Some(Instant::now());
            window.request_redraw();
        }
        &WindowEvent::Focused(f) => {
            let _ = r.window_state.handle_message(
                WM_ACTIVATEAPP,
                usize::from(f),
                0,
                false,
                &mut r.window_flags,
                &mut r.window_cursor,
                None,
            );
            r.host.input.set_focus(f);
        }
        WindowEvent::KeyboardInput { event, .. } => {
            if let PhysicalKey::Code(k) = event.physical_key {
                r.host
                    .input
                    .keyboard
                    .key(k, event.state == ElementState::Pressed);
            }
        }
        WindowEvent::RedrawRequested => {
            if r.fast_frames {
                return;
            }
            match frame(r) {
                Frame::Continue => {}
                Frame::Exit => {
                    save_on_exit(r);
                    el.exit();
                }
            }
        }
        _ => {}
    }
}

fn load_replay_slots(dir: &std::path::Path) -> Vec<(usize, String, Replay)> {
    let replay_dir = dir.join("replay");
    let mut out = Vec::new();
    for i in 0..25usize {
        let name = format!("th9_{:02}.rpy", i + 1);
        let path = replay_dir.join(&name);
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        match Replay::parse(&bytes) {
            Ok(replay) => out.push((i, format!("./replay/{name}"), replay)),
            Err(e) => log::warn!("{name}: {e}"),
        }
    }
    let mut user = Vec::new();
    if let Ok(read_dir) = std::fs::read_dir(&replay_dir) {
        for entry in read_dir.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.len() == 14 && name.starts_with("th9_ud") && name.ends_with(".rpy") {
                user.push(name);
            }
        }
    }
    user.sort();
    for (user_index, name) in user.into_iter().take(25).enumerate() {
        let path = replay_dir.join(&name);
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        match Replay::parse(&bytes) {
            Ok(replay) => out.push((25 + user_index, format!("./replay/{name}"), replay)),
            Err(e) => log::warn!("{name}: {e}"),
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GameplayStep {
    Continue,
    ExitToTitle,
    ExitToResult,
    ExitToNextStage,
    ExitToEnding,
    ExitToFreshStage,
}

struct FinishedGameplay {
    record: ScoreRecord,
    gm: GameManager,
    replay_save: Option<ReplaySaveSnapshot>,
}

fn take_finished_gameplay(r: &mut Running, with_replay: bool) -> Option<FinishedGameplay> {
    let gameplay = r.gameplay.as_mut()?;
    r.session.score = gameplay.score.clone();
    gameplay.gm.cut_chain();
    let record = gameplay.finalize_result_record();
    let gm = gameplay.gm.clone();
    let replay_save = if with_replay {
        gameplay.replay_save_snapshot()
    } else {
        None
    };
    gameplay.gm.finalize_deleted();
    r.gameplay = None;
    Some(FinishedGameplay {
        record,
        gm,
        replay_save,
    })
}

fn play_music_id_by_mode(r: &mut Running, id: i32) {
    match r.session.config.music_mode {
        1 => r.audio.play_music_id(id),
        2 => r.audio.play_midi_id(id),
        _ => {}
    }
}

fn update_gameplay(r: &mut Running) -> GameplayStep {
    let Some(gameplay) = r.gameplay.as_mut() else {
        return GameplayStep::Continue;
    };
    gameplay.update(
        &mut r.session.inputs,
        &mut r.session.rng,
        &r.session.config,
    );
    let sounds = gameplay.take_sounds();
    for (id, pan) in sounds {
        if let Ok(id) = usize::try_from(id) {
            r.audio.play_sound_now(id, pan, None);
        }
    }
    let music_id = gameplay.music_id;
    let music_mode = r.session.config.music_mode;
    let fade_out_music = gameplay.take_fade_out_music();
    if fade_out_music {
        if music_mode == 2 {
            r.audio.fade_out_midi(3_000);
        } else {
            r.audio.fade_out_bgm(3.0);
        }
    }
    let events = gameplay.take_ascii_events();
    let mut step = GameplayStep::Continue;
    for event in events {
        match event {
            crate::core::ascii::AsciiEvent::PlaySound { id, pan } => {
                if let Ok(id) = usize::try_from(id) {
                    r.audio.play_sound_now(id, pan, None);
                }
            }
            crate::core::ascii::AsciiEvent::PauseBgm(paused) => {
                r.audio.pause_bgm(paused);
            }
            crate::core::ascii::AsciiEvent::ResumeAfterPause => {
                r.audio.pause_bgm(false);
            }
            crate::core::ascii::AsciiEvent::StopAudio => {
                r.audio.stop_bgm();
            }
            crate::core::ascii::AsciiEvent::StartLoadedMusic => {
                if music_mode == 1 {
                    r.audio.play_music_id(music_id);
                } else if music_mode == 2 {
                    r.audio.play_midi_id(music_id);
                }
            }
            crate::core::ascii::AsciiEvent::SetSupervisorState(state) => match state {
                1 => step = GameplayStep::ExitToTitle,
                6 => step = GameplayStep::ExitToResult,
                3 | 10 => step = GameplayStep::ExitToNextStage,
                9 => step = GameplayStep::ExitToEnding,
                11 | 13 => step = GameplayStep::ExitToFreshStage,
                _ => log::warn!("supervisor scene command {state} requested"),
            },
            crate::core::ascii::AsciiEvent::CleanupGameplayState
            | crate::core::ascii::AsciiEvent::ScreenTransitionCountdown(_) => {}
        }
    }
    if let Some(state) = gameplay.take_supervisor_state() {
        match state {
            1 => step = GameplayStep::ExitToTitle,
            6 => step = GameplayStep::ExitToResult,
            3 | 10 => step = GameplayStep::ExitToNextStage,
            9 => step = GameplayStep::ExitToEnding,
            11 | 13 => step = GameplayStep::ExitToFreshStage,
            _ => log::warn!("supervisor scene command {state} requested"),
        }
    }
    step
}

fn save_pending_replay(r: &mut Running, path: &str, name: &[u8; 9]) {
    let Some(mut snapshot) = r.pending_replay.take() else {
        log::warn!(
            "replay save requested ({path}, {:?}) but no recording is pending",
            String::from_utf8_lossy(name)
        );
        return;
    };
    let Some(bytes) = snapshot.replay.save_replay(
        name,
        &snapshot.date,
        &snapshot.gm,
        &mut r.session.rng,
    ) else {
        log::warn!("replay save requested ({path}) but no recording data exists");
        return;
    };
    let target = r.data.dir.join(path);
    if let Some(parent) = target.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        log::warn!("replay save {path}: {e}");
        return;
    }
    match std::fs::write(&target, &bytes) {
        Ok(()) => {
            log::info!("replay saved to {}", target.display());
            r.title.set_replay_slots(load_replay_slots(&r.data.dir));
        }
        Err(e) => log::warn!("replay save {path}: {e}"),
    }
}

fn start_gameplay(r: &mut Running, info: GameManager) -> anyhow::Result<()> {
    let replay_file = if info.flags & 8 != 0 && !info.selected_replay_path.is_empty() {
        let path = info.selected_replay_path.as_str();
        if path.starts_with("demo/") {
            r.data.archive.read(path).ok()
        } else {
            let relative = path.trim_start_matches("./");
            std::fs::read(r.data.dir.join(relative)).ok()
        }
    } else {
        None
    };
    let gameplay = Gameplay::load(
        info,
        &r.data.archive,
        &mut r.rec,
        &mut r.session.rng,
        &mut r.session.score,
        &r.session.config,
        replay_file,
    )?;
    log::info!(
        "stage started: index {} ({}) mode {} difficulty {}",
        gameplay.selected_stage(),
        gameplay.stage_name(),
        gameplay.gm.game_mode,
        gameplay.gm.difficulty
    );
    let music_id = gameplay.music_id;
    r.gameplay = Some(gameplay);
    if r.session.config.music_mode == 1 {
        r.audio.play_music_id(music_id);
    } else if r.session.config.music_mode == 2 {
        r.audio.play_midi_id(music_id);
    }
    Ok(())
}

fn enter_title(
    r: &mut Running,
    show_result: bool,
    finished: Option<FinishedGameplay>,
) {
    r.ending = None;
    let (record, gm, replay_save) = match finished {
        Some(finished) => (
            Some(finished.record),
            Some(finished.gm),
            finished.replay_save,
        ),
        None => (None, None, None),
    };
    r.pending_replay = if show_result { replay_save } else { None };
    r.pending_result = None;
    r.audio.pause_bgm(false);
    r.title = MainMenu::new();
    if let Some(record) = record {
        r.title.set_result_score_record(record);
    }
    if let Some(gm) = gm {
        r.title.gm = gm;
    }
    r.title.loading_thread(&mut r.manager, &mut r.session.rng);
    if show_result {
        r.title.set_state(TITLE_SCREEN_RESULT_NAME_ENTRY);
    }
    r.title_effects = ScreenEffectManager::new();
    r.title_effects.start_effect(
        ScreenEffectKind::FullFadeIn,
        70,
        0x00FF_FFFF,
        0,
        0,
        35,
        2,
    );
    match r.data.read("title/title00.png") {
        Ok(bytes) => {
            if let Err(e) = r
                .manager
                .load_surface(0, "title/title00.png", &bytes, &mut r.rec)
            {
                log::warn!("title surface: {e:#}");
            } else {
                r.title.loaded_surface = Some("title/title00.png");
            }
        }
        Err(e) => log::warn!("title surface: {e}"),
    }
    if show_result {
        r.audio.stop_bgm();
    } else {
        play_music_id_by_mode(r, 0);
    }
}

fn reset_to_title(r: &mut Running, show_result: bool) {
    let finished = take_finished_gameplay(r, show_result);
    enter_title(r, show_result, finished);
}

fn start_next_stage(r: &mut Running) {
    let result = {
        let Some(previous) = r.gameplay.as_ref() else {
            return;
        };
        Gameplay::load_next_stage(
            previous,
            &r.data.archive,
            &mut r.rec,
            &mut r.session.rng,
            &mut r.session.score,
            &r.session.config,
        )
    };
    match result {
        Ok(next) => {
            log::info!(
                "next stage started: index {} ({}) mode {} difficulty {}",
                next.selected_stage(),
                next.stage_name(),
                next.gm.game_mode,
                next.gm.difficulty
            );
            r.session.score = next.score.clone();
            let music_id = next.music_id;
            r.ending = None;
            r.pending_replay = None;
            r.pending_result = None;
            r.gameplay = Some(next);
            play_music_id_by_mode(r, music_id);
        }
        Err(e) => {
            log::error!("cannot start next stage: {e:#}");
            let finished = take_finished_gameplay(r, false);
            enter_title(r, false, finished);
        }
    }
}

fn start_fresh_stage(r: &mut Running) {
    let prepared = r.gameplay.as_ref().map(|previous| {
        (
            previous.fresh_stage_game_manager(),
            previous.score.clone(),
        )
    });
    let Some((gm, score)) = prepared else {
        return;
    };
    r.session.score = score;
    match Gameplay::load(
        gm,
        &r.data.archive,
        &mut r.rec,
        &mut r.session.rng,
        &mut r.session.score,
        &r.session.config,
        None,
    ) {
        Ok(next) => {
            log::info!(
                "fresh stage started: index {} ({}) mode {} difficulty {}",
                next.selected_stage(),
                next.stage_name(),
                next.gm.game_mode,
                next.gm.difficulty
            );
            r.session.score = next.score.clone();
            let music_id = next.music_id;
            r.ending = None;
            r.pending_replay = None;
            r.pending_result = None;
            r.gameplay = Some(next);
            play_music_id_by_mode(r, music_id);
        }
        Err(e) => {
            log::error!("cannot start fresh stage: {e:#}");
            let finished = take_finished_gameplay(r, false);
            enter_title(r, false, finished);
        }
    }
}

fn start_ending(r: &mut Running) {
    let Some(finished) = take_finished_gameplay(r, false) else {
        return;
    };
    let character = finished.gm.sides[0].character_id;
    let difficulty = finished.gm.difficulty;
    let game_mode = finished.gm.game_mode;
    r.pending_result = Some((finished.record, finished.gm));
    r.pending_replay = None;
    let mut ending = Ending::new();
    let started = {
        let mut host = EndingAnmHost {
            anm: &mut r.manager,
            archive: &r.data.archive,
            rec: &mut r.rec,
            rng: &mut r.session.rng,
        };
        ending.added_callback(
            &mut host,
            character,
            difficulty,
            game_mode,
            &mut r.session.score,
        )
    };
    if started {
        log::info!("ending started: character {character}");
        r.ending = Some(ending);
    } else {
        log::warn!("ending script for character {character} could not be loaded");
        let finished = r.pending_result.take().map(|(record, gm)| FinishedGameplay {
            record,
            gm,
            replay_save: None,
        });
        enter_title(r, true, finished);
    }
}

fn update_ending(r: &mut Running) {
    let Some(mut ending) = r.ending.take() else {
        return;
    };
    let shared_input = r.session.inputs.shared().clone();
    let still_running = {
        let mut host = EndingAnmHost {
            anm: &mut r.manager,
            archive: &r.data.archive,
            rec: &mut r.rec,
            rng: &mut r.session.rng,
        };
        let running = ending.on_update(&mut host, &shared_input, 1.0);
        if !running {
            ending.deleted_callback(&mut host);
        }
        running
    };
    let mut ended = !still_running;
    for event in ending.take_events() {
        match event {
            EndingEvent::StopMusic => r.audio.stop_bgm(),
            EndingEvent::PlayMusic { track } => play_music_id_by_mode(r, track),
            EndingEvent::FadeOutMusic { seconds } => {
                if r.session.config.music_mode == 2 {
                    let ms = (seconds.max(0.0) * 1000.0) as u32;
                    r.audio.fade_out_midi(ms);
                } else {
                    r.audio.fade_out_bgm(seconds);
                }
            }
            EndingEvent::ReturnToTitle => ended = true,
        }
    }
    if ended {
        let finished = r.pending_result.take().map(|(record, gm)| FinishedGameplay {
            record,
            gm,
            replay_save: None,
        });
        enter_title(r, true, finished);
    } else {
        r.ending = Some(ending);
    }
}

fn is_fullscreen_key(alt: bool, key: PhysicalKey) -> bool {
    match key {
        PhysicalKey::Code(KeyCode::F11) => true,
        PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) => alt,
        _ => false,
    }
}

/// Exact physical client size of the windowed mode: 1024×768 pixels.
fn default_windowed_size() -> winit::dpi::PhysicalSize<u32> {
    winit::dpi::PhysicalSize::new(DEFAULT_WINDOWED_WIDTH, DEFAULT_WINDOWED_HEIGHT)
}

/// Port policy: every launch starts in borderless fullscreen regardless of
/// the saved `th09.cfg` window-mode byte.
fn force_launch_fullscreen(config: &mut GameConfig) {
    config.windowed = 0;
}

fn apply_windowed_constraints(window: &Window) {
    // Some Wayland shells keep a maximized state across unset_fullscreen;
    // clear it so the new constraints are honored.
    window.set_maximized(false);
    // request_inner_size is advisory on Wayland (and is ignored while the
    // previous configure is still fullscreen/maximized). xdg min/max
    // constraints force the compositor to configure the exact 1024x768
    // inner size instead of leaving the fullscreen dimensions in place.
    let size = default_windowed_size();
    window.set_min_inner_size(Some(size));
    window.set_max_inner_size(Some(size));
}

/// On COSMIC after the fixed windowed window exists, plain fullscreen
/// toggles preserve its user-moved position and size; no constraints or size
/// requests are needed (and COSMIC ignores them for tiled-state floats).
fn apply_cosmic_window_mode(window: &Window, fullscreen: bool) {
    if fullscreen {
        window.set_fullscreen(Some(Fullscreen::Borderless(None)));
    } else {
        window.set_fullscreen(None);
    }
    log::debug!(
        "window mode: fullscreen={fullscreen} inner={}x{} (COSMIC toggle)",
        window.inner_size().width,
        window.inner_size().height
    );
}

fn apply_window_mode(window: &Window, fullscreen: bool) {
    if fullscreen {
        window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        // Mir/Miriway resolves the constraints against the bordered window
        // and refuses fullscreen if a fixed 1024x768 max is still active.
        window.set_min_inner_size(Option::<winit::dpi::PhysicalSize<u32>>::None);
        window.set_max_inner_size(Option::<winit::dpi::PhysicalSize<u32>>::None);
    } else {
        window.set_fullscreen(None);
        apply_windowed_constraints(window);
        // Match th08-rs/th10-rs: request the fixed windowed size immediately
        // alongside the non-resizable constraints.
        let _ = window.request_inner_size(default_windowed_size());
    }
    log::debug!(
        "window mode: fullscreen={fullscreen} inner={}x{}",
        window.inner_size().width,
        window.inner_size().height
    );
}

/// COSMIC marks every floating window with xdg tiled states (for corner
/// clipping), so cosmic-comp keeps a window's first size and ignores later
/// min/max/request_inner_size changes (pop-os/cosmic-comp#3029). Switching to
/// windowed mode creates a fresh fixed 1024x768 window whose first size is
/// therefore the requested 4:3 one.
fn desktop_is_cosmic(value: &str) -> bool {
    value.to_ascii_uppercase().contains("COSMIC")
}

fn is_cosmic_desktop() -> bool {
    ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP"]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok())
        .any(|value| desktop_is_cosmic(&value))
}

fn window_attrs(headless: bool, fullscreen: bool) -> winit::window::WindowAttributes {
    let mut attrs = Window::default_attributes()
        .with_title(WINDOW_TITLE)
        .with_inner_size(default_windowed_size())
        // th08-rs/th10-rs fixed-size windowed mode: non-resizable from map so
        // Wayland compositors keep the 4:3 min/max hints across transitions.
        .with_resizable(false)
        .with_visible(!headless);
    if !headless && fullscreen {
        attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
    }
    crate::icon::attrs(attrs)
}

pub fn run(dir: PathBuf, settings: Settings) {
    let mut window_state = GameWindow::new();
    let mut window_flags = 0u32;
    let instance = check_for_running_game_instance(&mut window_state, &mut window_flags);
    if instance.result != 0 {
        log::error!("another game instance is already running");
        return;
    }
    let _instance_lock = instance.lock;
    let el = EventLoop::<UserEvent>::with_user_event()
        .build()
        .expect("event loop");
    let mut app = DesktopApp {
        shell: Shell::Loading,
        window: None,
        step: None,
        setup: settings,
        game_dir: dir,
        alt: false,
        fullscreen: true,
    };
    el.run_app(&mut app).expect("run");
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_window_title_uses_fullwidth_space_tilde_and_trailing_period() {
        assert_eq!(
            WINDOW_TITLE,
            "東方花映塚　～ Phantasmagoria of Flower View."
        );
        let chars: Vec<char> = WINDOW_TITLE.chars().collect();
        assert_eq!(chars.get(5), Some(&'　'));
        assert_eq!(chars.get(6), Some(&'～'));
        assert_eq!(chars.get(7), Some(&' '));
        assert!(WINDOW_TITLE.ends_with("Phantasmagoria of Flower View."));
        assert_eq!(WINDOW_TITLE.matches('　').count(), 1);
        assert_eq!(WINDOW_TITLE.matches('～').count(), 1);
        assert!(!chars.windows(2).any(|w| w[0] == ' ' && w[1] == '～'));
        assert!(!WINDOW_TITLE.contains("v1.50a"));
    }

    #[test]
    fn cosmic_desktop_detection_matches_tokens() {
        assert!(desktop_is_cosmic("COSMIC"));
        assert!(desktop_is_cosmic("cosmic:GNOME"));
        assert!(!desktop_is_cosmic("GNOME"));
        assert!(!desktop_is_cosmic("KDE"));
    }

    #[test]
    fn window_defaults_start_fullscreen_and_use_1024x768_windowed_size() {
        let size = default_windowed_size();
        assert_eq!((size.width, size.height), (1024, 768));
        let mut config = GameConfig::initialize();
        config.windowed = 1;
        force_launch_fullscreen(&mut config);
        assert_eq!(config.windowed, 0);
        assert_eq!(default_windowed_size().width, DEFAULT_WINDOWED_WIDTH);
        assert_eq!(default_windowed_size().height, DEFAULT_WINDOWED_HEIGHT);
        assert_eq!(default_windowed_size().width * 3, default_windowed_size().height * 4);
    }
}
