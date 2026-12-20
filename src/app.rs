//! Wayland window and message loop (winit) for the TH09 port.
//!
//! The app loads the real `th09.dat` ANM resources, drives the translated
//! title screen state machine (start menu and options), and mirrors its
//! audio events to the pure-Rust `oxisound-pulse` mixer.

use crate::audio::audio::{Audio, AudioConfig};
use crate::core::anm_manager::AnmManager;
use crate::core::game::Session;
use crate::core::title::{
    RESULT_TEXT_ANM_SLOT, TEXT_ANM_SLOT, TITLE_ANM_SLOT, TitleEvent, TitleScreen,
};
use crate::formats::cfg::GameConfig;
use crate::formats::score::ScoreData;
use crate::out::drawlist::{Recorder, Renderer as _};
use crate::pacer::{Pacer, Tick};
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

pub const WINDOW_TITLE: &str = "東方花映塚 ～ Phantasmagoria of Flower View.";
const SPIN: std::time::Duration = std::time::Duration::from_micros(1500);

struct Running {
    window: Arc<Window>,
    data: GameData,
    session: Session,
    host: AppHost,
    audio: Audio,
    gfx: Gfx,
    rec: Recorder,
    pacer: Pacer,
    settings: Settings,
    wake: Option<Instant>,
    manager: AnmManager,
    title: TitleScreen,
    input_script: Option<InputScript>,
}

enum Shell {
    Loading,
    Running(Box<Running>),
}

enum UserEvent {
    Ready(Box<Running>),
    Failed { msg: String },
}

struct App {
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
    let mut manager = AnmManager::new();
    for (slot, path) in [
        (TEXT_ANM_SLOT, "text.anm"),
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
    let mut title = TitleScreen::new();
    title.setup_after_anm(&mut manager, &mut session.rng);
    title.loaded_surface = Some("title/title00.png");

    let input_script = settings.input.as_deref().and_then(|s| {
        let parsed = InputScript::parse(s);
        if parsed.is_none() {
            log::warn!("TH09_INPUT={s}: invalid scripted input; ignored");
        }
        parsed
    });
    let mut gfx = Gfx::new(window.clone(), display).await?;
    gfx.set_font(settings.font.as_deref());

    Ok(Box::new(Running {
        window,
        data,
        session,
        host: AppHost::new(Storage::new(settings.save_dir.clone())),
        audio,
        gfx,
        rec,
        pacer: Pacer::new(settings.turbo),
        settings,
        wake: None,
        manager,
        title,
        input_script,
    }))
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(
            el.create_window(window_attrs(self.fullscreen))
                .expect("create Wayland window"),
        );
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
                let fullscreen = r.session.config.windowed == 0;
                r.window
                    .set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
                self.fullscreen = fullscreen;
                r.pacer.start(Instant::now());
                self.window().request_redraw();
                self.shell = Shell::Running(r);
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

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        if let WindowEvent::ModifiersChanged(m) = &ev {
            self.alt = m.state().alt_key();
        }
        if let WindowEvent::KeyboardInput { event, .. } = &ev
            && event.state == ElementState::Pressed
            && is_fullscreen_key(self.alt, event.physical_key)
        {
            if !event.repeat {
                self.set_fullscreen(!self.fullscreen);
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
    }
}

impl App {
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

    fn set_fullscreen(&mut self, on: bool) {
        self.fullscreen = on;
        self.window()
            .set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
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
        r.session.tick(&raw);
        let mut events = Vec::new();
        {
            let Session {
                config,
                score,
                rng,
                inputs,
                ..
            } = &mut r.session;
            r.title.update(
                &mut r.manager,
                inputs.shared(),
                config,
                score,
                rng,
                &mut r.rec,
                &mut events,
            );
        }
        for ev in events {
            match ev {
                TitleEvent::PlaySe { id, pan } => r.audio.play_se(id, pan, None),
                TitleEvent::PlayMusic(id) => {
                    if r.session.config.music_mode == 1 {
                        r.audio.play_music_id(id);
                    } else if r.session.config.music_mode == 2 {
                        log::info!("MIDI mode selected; track {id} not rendered yet");
                    }
                }
                TitleEvent::StopMusic => r.audio.stop_bgm(),
                TitleEvent::LoadSurface(name) => match r.data.read(name) {
                    Ok(bytes) => {
                        if let Err(e) = r.manager.load_surface(0, name, &bytes, &mut r.rec) {
                            log::warn!("surface {name}: {e:#}");
                        }
                    }
                    Err(e) => log::warn!("surface {name}: {e}"),
                },
                TitleEvent::VolumesChanged { bgm, sfx } => r.audio.set_volumes(bgm, sfx),
                TitleEvent::FullscreenChanged(fullscreen) => {
                    r.window
                        .set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
                }
                TitleEvent::Quit => return Frame::Exit,
            }
        }
    }
    let size = r.window.inner_size();
    r.gfx.resize(size.width, size.height);
    let capture = r
        .settings
        .shot
        .is_some_and(|frame| r.session.frame >= frame);
    r.title.draw(&r.manager, &mut r.rec);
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
    r.window.request_redraw();
    Frame::Continue
}

fn game_event(el: &ActiveEventLoop, r: &mut Running, window: &Arc<Window>, ev: &WindowEvent) {
    match ev {
        &WindowEvent::CloseRequested => {
            save_on_exit(r);
            el.exit();
        }
        &WindowEvent::Resized(s) => {
            r.gfx.resize(s.width, s.height);
            r.wake = Some(Instant::now());
            window.request_redraw();
        }
        &WindowEvent::Occluded(false) => {
            r.wake = Some(Instant::now());
            window.request_redraw();
        }
        &WindowEvent::Focused(f) => {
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
        WindowEvent::RedrawRequested => match frame(r) {
            Frame::Continue => {}
            Frame::Exit => {
                save_on_exit(r);
                el.exit();
            }
        },
        _ => {}
    }
}

fn is_fullscreen_key(alt: bool, key: PhysicalKey) -> bool {
    match key {
        PhysicalKey::Code(KeyCode::F11) => true,
        PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) => alt,
        _ => false,
    }
}

fn window_attrs(fullscreen: bool) -> winit::window::WindowAttributes {
    let attrs = Window::default_attributes()
        .with_title(WINDOW_TITLE)
        .with_inner_size(winit::dpi::LogicalSize::new(960.0, 720.0))
        .with_resizable(true)
        .with_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
    crate::icon::attrs(attrs)
}

pub fn run(dir: PathBuf, settings: Settings) {
    let el = EventLoop::<UserEvent>::with_user_event()
        .build()
        .expect("event loop");
    let mut app = App {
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
