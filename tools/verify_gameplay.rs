//! End-to-end live verification for th09-rs using real 東方花映塚 assets.
//!
//! Usage:
//!     cargo run --release --example verify_gameplay -- /path/to/th09_assets [case]
//!     TH09_ASSETS_DIR=/path/to/th09_assets cargo run --release --example verify_gameplay
//!
//! Visual cases launch the real Wayland/Vulkan binary hidden but headless
//! (`TH09_HEADLESS=1`), fast-forwarding 60 Hz logic frames without rendering
//! non-capture swapchain frames (`TH09_FAST_FRAMES=1`) and verifying its
//! 640x480 offscreen captures. Each app run uses a temporary sandbox with
//! hardlinked/asset-linked `th09.dat`/`thbgm.dat` so `th09.cfg`, `score.dat`,
//! logs or `replay/` writes never modify the user's assets directory. The
//! normal game launch never sets headless/fast flags and remains visible
//! fullscreen. Core cases load the same real archive into the translated
//! gameplay/front/replay/ending/audio subsystems directly.

#![forbid(unsafe_code)]
#![allow(clippy::too_many_arguments)]

use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use th09::core::spriteengine::AnmManager;
use th09::core::sprite::AnmVm;
use th09::core::ending::{Ending, EndingEvent, EndingHost};
use th09::core::gamemanager::GameManagerState;
use th09::core::gamemanager::gameplay::Gameplay;
use th09::core::unsorted::input::{InputStates, ReplayInputState, SHOT};
use th09::core::player::PlayerFrameInputs;
use th09::core::unsorted::rng::Rng;
use th09::core::screeneffect::ScreenEffectRect;
use th09::formats::archive::Archive;
use th09::formats::cfg::GameConfig;
use th09::formats::replay::{Replay, STAGE_COUNT};
use th09::formats::score::ScoreData;
use th09::out::drawlist::Recorder;
use th09::sources::GameData;

type Result<T> = std::result::Result<T, String>;

fn check(condition: bool, message: impl Into<String>) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn resolve_assets() -> Option<PathBuf> {
    if let Ok(dir) = env::var("TH09_ASSETS_DIR")
        && !dir.is_empty()
    {
        return Some(PathBuf::from(dir));
    }
    if let Ok(dir) = env::var("TH09_DIR")
        && !dir.is_empty()
    {
        return Some(PathBuf::from(dir));
    }
    None
}

fn app_binary() -> Result<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(examples) = exe.parent()
        && let Some(profile_dir) = examples.parent()
    {
        let candidate = profile_dir.join("th09");
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    for profile in ["release", "debug"] {
        let candidate = repo_root().join("target").join(profile).join("th09");
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err("missing target/<profile>/th09; build it with `cargo build --release --bin th09`"
        .to_owned())
}

struct Frame {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

fn load_png(path: &Path) -> Result<Frame> {
    let image = image::open(path)
        .map_err(|e| format!("cannot decode {}: {e}", path.display()))?
        .to_rgb8();
    let (width, height) = image.dimensions();
    Ok(Frame {
        width,
        height,
        rgb: image.into_raw(),
    })
}

struct ImageStats {
    non_black_pct: f64,
    mean_luma: f64,
    distinct_colors: usize,
}

fn image_stats(frame: &Frame) -> ImageStats {
    let mut non_black = 0usize;
    let mut luma_sum = 0u64;
    let mut colors = HashSet::new();
    for px in frame.rgb.as_chunks::<3>().0 {
        let (r, g, b) = (px[0], px[1], px[2]);
        if r > 8 || g > 8 || b > 8 {
            non_black += 1;
        }
        luma_sum += (u64::from(r) * 299 + u64::from(g) * 587 + u64::from(b) * 114) / 1000;
        if colors.len() < 4096 {
            colors.insert((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b));
        }
    }
    let pixels = frame.rgb.len() / 3;
    let denom = pixels.max(1) as f64;
    ImageStats {
        non_black_pct: 100.0 * non_black as f64 / denom,
        mean_luma: luma_sum as f64 / denom,
        distinct_colors: colors.len(),
    }
}

fn diff_pct(a: &Frame, b: &Frame) -> Result<f64> {
    check(
        a.rgb.len() == b.rgb.len(),
        format!(
            "frame size mismatch: {}x{} vs {}x{}",
            a.width, a.height, b.width, b.height
        ),
    )?;
    let pixels = a.rgb.len() / 3;
    let mut changed = 0usize;
    for (pa, pb) in a.rgb.as_chunks::<3>().0.iter().zip(b.rgb.as_chunks::<3>().0) {
        let delta = pa[0].abs_diff(pb[0]) as u16
            + pa[1].abs_diff(pb[1]) as u16
            + pa[2].abs_diff(pb[2]) as u16;
        if delta > 15 {
            changed += 1;
        }
    }
    Ok(100.0 * changed as f64 / pixels.max(1) as f64)
}

fn temp_dir() -> Result<PathBuf> {
    let dir = env::temp_dir().join("th09-verify-gameplay");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("create {}: {e}", dir.display()))?;
    Ok(dir)
}

fn temp_png(tag: &str) -> Result<PathBuf> {
    Ok(temp_dir()?.join(format!("{tag}.png")))
}

fn link_asset(source: &Path, destination: &Path) -> Result<()> {
    if destination.exists() {
        std::fs::remove_file(destination)
            .map_err(|e| format!("remove {}: {e}", destination.display()))?;
    }
    if std::fs::hard_link(source, destination).is_ok() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(source, destination).map_err(|e| {
            format!(
                "link {} -> {}: {e}",
                destination.display(),
                source.display()
            )
        })
    }
    #[cfg(not(unix))]
    {
        std::fs::copy(source, destination)
            .map(|_| ())
            .map_err(|e| format!("copy {}: {e}", destination.display()))
    }
}

fn make_assets_sandbox(real_assets: &Path, tag: &str) -> Result<PathBuf> {
    let sandbox = temp_dir()?.join(format!("sandbox-{tag}"));
    if sandbox.exists() {
        std::fs::remove_dir_all(&sandbox)
            .map_err(|e| format!("remove sandbox {}: {e}", sandbox.display()))?;
    }
    std::fs::create_dir_all(sandbox.join("replay"))
        .map_err(|e| format!("create sandbox {}: {e}", sandbox.display()))?;
    for name in ["th09.dat", "thbgm.dat", "th09.cfg", "score.dat"] {
        let source = real_assets.join(name);
        if source.is_file() {
            let destination = sandbox.join(name);
            if name == "th09.cfg" || name == "score.dat" {
                // Keep writable saves out of the user's asset directory while
                // preserving deterministic input configuration if present.
                std::fs::copy(&source, &destination)
                    .map_err(|e| format!("copy {}: {e}", destination.display()))?;
            } else {
                link_asset(&source, &destination)?;
            }
        }
    }
    if !sandbox.join("th09.dat").exists() {
        return Err(format!(
            "assets directory {} is missing th09.dat",
            real_assets.display()
        ));
    }
    if !sandbox.join("thbgm.dat").exists() {
        return Err(format!(
            "assets directory {} is missing thbgm.dat",
            real_assets.display()
        ));
    }
    Ok(sandbox)
}

fn run_app(
    binary: &Path,
    assets: &Path,
    tag: &str,
    shot_frame: u32,
    input_script: Option<&str>,
    no_audio: bool,
    rust_log: Option<&str>,
) -> Result<(PathBuf, String)> {
    run_app_with_env(
        binary,
        assets,
        tag,
        shot_frame,
        input_script,
        no_audio,
        rust_log,
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
fn run_app_with_env(
    binary: &Path,
    assets: &Path,
    tag: &str,
    shot_frame: u32,
    input_script: Option<&str>,
    no_audio: bool,
    rust_log: Option<&str>,
    extra_env: &[(&str, Option<&str>)],
) -> Result<(PathBuf, String)> {
    let png = temp_png(tag)?;
    if png.exists() {
        std::fs::remove_file(&png).map_err(|e| format!("remove {}: {e}", png.display()))?;
    }
    let sandbox = make_assets_sandbox(assets, tag)?;
    let mut cmd = Command::new(binary);
    cmd.current_dir(&sandbox)
        .arg("--assets")
        .arg(&sandbox)
        .env("TH09_SEED", "12345")
        .env("TH09_HEADLESS", "1")
        .env("TH09_FAST_FRAMES", "1")
        .env("TH09_FAST_BOOT", "1")
        .env("TH09_SHOT", shot_frame.to_string())
        .env("TH09_SHOT_PATH", &png)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match input_script {
        Some(script) => {
            cmd.env("TH09_INPUT", script);
        }
        None => {
            cmd.env_remove("TH09_INPUT");
        }
    }
    if no_audio {
        cmd.env("TH09_NO_AUDIO", "1");
    } else {
        cmd.env_remove("TH09_NO_AUDIO");
    }
    match rust_log {
        Some(spec) => {
            cmd.env("RUST_LOG", spec);
        }
        None => {
            cmd.env_remove("RUST_LOG");
        }
    }
    if env::var_os("WAYLAND_DISPLAY").is_none() {
        cmd.env("WAYLAND_DISPLAY", "wayland-0");
    }
    if env::var_os("XDG_RUNTIME_DIR").is_none() {
        cmd.env("XDG_RUNTIME_DIR", "/run/user/1000");
    }
    for (key, value) in extra_env {
        match value {
            Some(value) => {
                cmd.env(key, value);
            }
            None => {
                cmd.env_remove(key);
            }
        }
    }
    let output = cmd
        .output()
        .map_err(|e| format!("failed to run {}: {e}", binary.display()))?;
    let _ = std::fs::remove_dir_all(&sandbox);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if !output.status.success() {
        return Err(format!(
            "{tag}: app exited {:?}\n{}",
            output.status.code(),
            tail(&combined)
        ));
    }
    if !png.is_file() {
        return Err(format!(
            "{tag}: screenshot {} was not written\n{}",
            png.display(),
            tail(&combined)
        ));
    }
    Ok((png, combined))
}

fn tail(text: &str) -> String {
    let start = text.len().saturating_sub(1200);
    text[start..].to_owned()
}

fn case_live_title_fade(assets: &Path, binary: &Path) -> Result<()> {
    let (early_path, _) = run_app(binary, assets, "title_fade_10", 10, None, true, None)?;
    let (late_path, _) = run_app(binary, assets, "title_fade_100", 100, None, true, None)?;
    let early = load_png(&early_path)?;
    let late = load_png(&late_path)?;
    check(
        early.width >= 640 && early.height >= 480 && late.width >= 640 && late.height >= 480,
        "title frame is smaller than 640x480",
    )?;
    let stats = image_stats(&late);
    println!(
        "  title frame {}x{} non_black={:.2}% luma={:.1} colors={}",
        late.width,
        late.height,
        stats.non_black_pct,
        stats.mean_luma,
        stats.distinct_colors
    );
    check(stats.non_black_pct > 15.0, "title frame looks blank")?;
    check(stats.distinct_colors >= 200, "title frame has too few colors")?;
    let fade_diff = diff_pct(&early, &late)?;
    println!("  title fade delta frame 10 -> 100: {fade_diff:.2}%");
    check(fade_diff > 5.0, "title fade-in was not visible between frames 10 and 100")?;
    Ok(())
}

fn case_live_menu_options_navigation(assets: &Path, binary: &Path) -> Result<()> {
    let (title_path, _) = run_app(binary, assets, "title_base", 180, None, true, None)?;
    let options_script = "20:20;22:20;24:20;26:20;28:20;40:1000";
    let (open_path, _) = run_app(
        binary,
        assets,
        "options_open",
        180,
        Some(options_script),
        true,
        None,
    )?;
    let down_script = "20:20;22:20;24:20;26:20;28:20;40:1000;120:20";
    let (down_path, _) = run_app(
        binary,
        assets,
        "options_down",
        180,
        Some(down_script),
        true,
        None,
    )?;
    let title = load_png(&title_path)?;
    let open = load_png(&open_path)?;
    let down = load_png(&down_path)?;
    let open_diff = diff_pct(&title, &open)?;
    let nav_diff = diff_pct(&open, &down)?;
    println!("  options vs title: {open_diff:.2}%, cursor down: {nav_diff:.2}%");
    check(open_diff > 3.0, "options screen did not open from title")?;
    check(nav_diff > 0.02, "options cursor down had no visible effect")?;
    check(image_stats(&open).non_black_pct > 15.0, "options screen looks blank")?;
    Ok(())
}

fn case_live_stage1_gameplay(assets: &Path, binary: &Path) -> Result<()> {
    let (title_path, _) = run_app(binary, assets, "stage_title", 100, None, true, None)?;
    let script = "20:1000;40:1000;60:1000;120-180:1";
    let (stage_path, _) = run_app(
        binary,
        assets,
        "stage1_gameplay",
        180,
        Some(script),
        true,
        None,
    )?;
    let title = load_png(&title_path)?;
    let stage = load_png(&stage_path)?;
    let stats = image_stats(&stage);
    let diff = diff_pct(&title, &stage)?;
    println!(
        "  stage1 non_black={:.2}% luma={:.1} colors={} diff_vs_title={diff:.2}%",
        stats.non_black_pct, stats.mean_luma, stats.distinct_colors
    );
    check(stats.non_black_pct > 20.0, "stage1 gameplay frame looks blank")?;
    check(diff > 15.0, "stage1 did not leave the title screen")?;
    Ok(())
}

struct CoreSession {
    gameplay: Gameplay,
    rng: Rng,
    config: GameConfig,
    rec: Recorder,
}

fn load_real_story(assets: &Path) -> Result<CoreSession> {
    let data = GameData::open(assets)?;
    let config = GameConfig::initialize();
    let mut rng = Rng::new(12345);
    let mut score = ScoreData::default();
    let mut gm = GameManagerState {
        game_mode: 0,
        difficulty: 1,
        stage_number: 0,
        side0_life_setting: 10,
        side1_life_setting: 10,
        ..Default::default()
    };
    gm.sides[0].character_id = 0;
    gm.sides[0].selector = 0;
    gm.sides[1].selector = 1;
    let mut rec = Recorder::new();
    let gameplay = Gameplay::load(
        gm,
        &data.archive,
        &mut rec,
        &mut rng,
        &mut score,
        &config,
        None,
    )
    .map_err(|e| format!("load real gameplay: {e:#}"))?;
    Ok(CoreSession {
        gameplay,
        rng,
        config,
        rec,
    })
}

fn tick_inputs(inputs: &mut InputStates, keys: u16) {
    for state in &mut inputs.states {
        state.update_live(keys);
    }
    inputs.capture_all_history_from_live();
}

fn case_live_front_dialogue(assets: &Path, _binary: &Path) -> Result<()> {
    let mut session = load_real_story(assets)?;
    check(
        session.gameplay.front_manager.message.primary.is_some(),
        "real FrontMessage primary file was not loaded",
    )?;
    check(
        session.gameplay.front_manager.message.current_index >= 0,
        "intro dialogue was not active on load",
    )?;
    let mut inputs = InputStates::new();
    let mut saw_line = false;
    let mut saw_portrait_script = false;
    let mut draw_checked = false;
    let mut closed = false;
    for frame in 0..900u32 {
        let keys = if (30..360).contains(&frame) && frame % 8 == 0 {
            SHOT
        } else {
            0
        };
        tick_inputs(&mut inputs, keys);
        session
            .gameplay
            .update(&mut inputs, &mut session.rng, &session.config);
        saw_line |= session.gameplay.front_manager.message.text_line_index > 0
            || session
                .gameplay
                .front_manager
                .text_vms
                .iter()
                .any(|vm| vm.script_index >= 0);
        saw_portrait_script |= session
            .gameplay
            .front_manager
            .message_vms
            .iter()
            .any(|vm| vm.script_index >= 0);
        if !draw_checked && frame == 60 {
            let before = session.rec.draws.len();
            session.gameplay.draw(&mut session.rec);
            check(
                session.rec.draws.len() > before,
                "dialogue draw emitted no draw commands",
            )?;
            draw_checked = true;
        }
        if session.gameplay.front_manager.message.current_index < 0
            && !session.gameplay.front_manager.is_blocked()
        {
            closed = true;
            break;
        }
    }
    println!(
        "  dialogue: saw_line={saw_line} saw_portrait={saw_portrait_script} closed={closed}"
    );
    check(saw_line, "intro dialogue never drew a real message line")?;
    check(saw_portrait_script, "intro dialogue never ran a real portrait script")?;
    check(draw_checked, "dialogue draw pass did not run")?;
    check(closed, "intro dialogue did not finish after scripted confirm input")?;
    Ok(())
}

fn case_live_hud_and_result_transition(assets: &Path, _binary: &Path) -> Result<()> {
    let mut session = load_real_story(assets)?;
    check(
        session
            .gameplay
            .front_sides
            .iter()
            .all(|front| front.status_vms.iter().any(|vm| vm.script_index >= 0)),
        "real FrontSide HUD scripts were not loaded",
    )?;
    check(
        session
            .gameplay
            .front_manager
            .front_vms
            .iter()
            .any(|vm| vm.script_index >= 0),
        "real FrontManager panel scripts were not loaded",
    )?;
    let before = session.rec.draws.len();
    session.gameplay.draw(&mut session.rec);
    check(
        session.rec.draws.len() > before,
        "HUD draw emitted no commands",
    )?;
    let mut inputs = InputStates::new();
    for _ in 0..30 {
        tick_inputs(&mut inputs, 0);
        session
            .gameplay
            .update(&mut inputs, &mut session.rng, &session.config);
    }
    check(
        session.gameplay.gm.stage_frame_count >= 30,
        "real stage frame counter did not advance",
    )?;

    // Force the final life point and run the native Player death event into
    // FrontManager's 0/30/60/160/190-frame transition until the game-over menu.
    session.gameplay.gm.sides[0].runtime.value00 = 0.0;
    session.gameplay.players[0].header.state84 = 1;
    let frame_inputs = PlayerFrameInputs::default();
    session.gameplay.players[0].enter_death_state(
        &mut session.gameplay.gm,
        &mut session.rng,
        &frame_inputs,
    );
    check(
        session.gameplay.players[0].events.iter().any(|event| matches!(
            event,
            th09::core::player::PlayerEvent::SelectOpponentSide { .. }
        )),
        "forced final death did not emit SelectOpponentSide",
    )?;
    let mut saw_transition = false;
    let mut reached_menu = false;
    let mut frames = 0u32;
    for frame in 0..1500u32 {
        let keys = if frame % 8 == 0 { SHOT } else { 0 };
        tick_inputs(&mut inputs, keys);
        session
            .gameplay
            .update(&mut inputs, &mut session.rng, &session.config);
        if session.gameplay.front_manager.transition_vm_count > 0 {
            saw_transition = true;
        }
        if session.gameplay.gm.menu_state_97c8_active != 0 {
            reached_menu = true;
            frames = frame;
            break;
        }
    }
    let result_values = session.gameplay.front_manager.result_values;
    println!(
        "  HUD/result: transition={saw_transition} menu={reached_menu} frame={frames} values={result_values:?}"
    );
    check(saw_transition, "FrontManager death transition never started")?;
    check(reached_menu, "result transition never reached game-over menu state")?;
    check(
        session.gameplay.front_manager.transition_vm_count >= 2,
        "result bonus VMs were not initialized",
    )?;
    check(
        result_values.iter().any(|&value| value != 0),
        "result bonus values stayed zero",
    )?;
    check(
        session.gameplay.gm.sides[1].runtime.score > 0,
        "winning side did not receive result bonus score",
    )?;
    let before = session.rec.draws.len();
    session.gameplay.draw(&mut session.rec);
    check(
        session.rec.draws.len() > before,
        "result transition draw emitted no commands",
    )?;
    Ok(())
}

fn case_live_replay_playback(assets: &Path, _binary: &Path) -> Result<()> {
    let data = GameData::open(assets)?;
    let replay_name = data
        .archive
        .names()
        .into_iter()
        .find(|name| name.eq_ignore_ascii_case("demorpy0.rpy"))
        .ok_or_else(|| "real archive is missing demorpy0.rpy".to_owned())?;
    let bytes = data
        .archive
        .read(&replay_name)
        .map_err(|e| format!("read {replay_name}: {e}"))?;
    let replay = Replay::parse(&bytes).map_err(|e| format!("parse {replay_name}: {e}"))?;
    let stage = (0..STAGE_COUNT)
        .find(|&stage| {
            replay.streams[0][stage].is_some() && replay.streams[1][stage].is_some()
        })
        .ok_or_else(|| "demo replay has no complete stage stream".to_owned())?;
    let config = replay.payload.config.clone();
    let mut selection = GameManagerState {
        game_mode: i32::from(replay.payload.game_mode),
        replay_mode: i32::from(replay.payload.replay_mode),
        difficulty: i32::from(replay.payload.difficulty),
        stage_number: stage as i32,
        flags: 8,
        selected_replay_path: format!("demo/{replay_name}"),
        ..Default::default()
    };
    match selection.game_mode {
        0 => {
            selection.sides[0].selector = 0;
            selection.sides[1].selector = 1;
        }
        1 => {
            selection.sides[0].selector = 0;
            selection.sides[1].selector = 1;
        }
        _ => {
            let (left, right, game_mode) = match replay.payload.replay_mode {
                1 => (0, 1, 2),
                2 => (1, 0, 2),
                3 => (1, 1, 2),
                4 => (0, 0, 2),
                _ => (0, 0, 2),
            };
            selection.sides[0].selector = left;
            selection.sides[1].selector = right;
            selection.game_mode = game_mode;
        }
    }
    let mut rng = Rng::new(1);
    let mut score = ScoreData::default();
    let mut rec = Recorder::new();
    let mut gameplay = Gameplay::load(
        selection,
        &data.archive,
        &mut rec,
        &mut rng,
        &mut score,
        &config,
        Some(bytes),
    )
    .map_err(|e| format!("load real replay stage: {e:#}"))?;
    check(
        gameplay.replay.replay_mode == 1 && gameplay.replay.replay_data.is_some(),
        "replay manager did not enter playback mode",
    )?;
    check(
        gameplay.replay.playback_stage == stage,
        "replay playback stage index mismatch",
    )?;
    let header0 = replay.streams[0][stage]
        .as_ref()
        .map(|stream| stream.header.clone())
        .ok_or_else(|| "missing replay stream 0 header".to_owned())?;
    check(
        gameplay.gm.sides[0].character_id == i32::from(header0.character_id),
        "replay header did not restore side 0 character",
    )?;
    check(
        gameplay.gm.difficulty == i32::from(replay.payload.difficulty),
        "replay payload difficulty was not restored",
    )?;
    let mut inputs = InputStates::new();
    let frames = 120u32;
    for _ in 0..frames {
        gameplay.update(&mut inputs, &mut rng, &config);
    }
    check(
        gameplay.frame == u64::from(frames),
        format!("replay advanced {} frames, expected {frames}", gameplay.frame),
    )?;
    check(
        gameplay.replay.frame_counter == frames as i32,
        format!(
            "replay manager frame counter {} != {frames}",
            gameplay.replay.frame_counter
        ),
    )?;
    check(
        gameplay.replay.input_cursors[0] == frames as usize,
        "replay input stream cursor did not advance",
    )?;
    gameplay.draw(&mut rec);
    check(!rec.draws.is_empty(), "replay draw emitted no commands")?;
    println!(
        "  replay {replay_name}: stage={stage} frames={frames} cursors={:?}",
        gameplay.replay.input_cursors
    );
    Ok(())
}

struct RealEndingHost<'a> {
    archive: &'a Archive,
    anm: AnmManager,
    rec: Recorder,
    rng: Rng,
    loaded_anm: usize,
    loaded_surface: usize,
    drawn_surfaces: usize,
    drawn_vms: usize,
    drawn_squares: usize,
    texts: usize,
    cleared: usize,
}

impl<'a> RealEndingHost<'a> {
    fn new(archive: &'a Archive) -> Self {
        Self {
            archive,
            anm: AnmManager::new(),
            rec: Recorder::new(),
            rng: Rng::new(77),
            loaded_anm: 0,
            loaded_surface: 0,
            drawn_surfaces: 0,
            drawn_vms: 0,
            drawn_squares: 0,
            texts: 0,
            cleared: 0,
        }
    }
}

impl EndingHost for RealEndingHost<'_> {
    fn read_file(&mut self, path: &str) -> Option<Vec<u8>> {
        self.archive.read(path).ok()
    }

    fn load_anm(&mut self, slot: usize, path: &str) -> bool {
        let Some(bytes) = self.archive.read(path).ok() else {
            return false;
        };
        let ok = self
            .anm
            .load_anm(slot, path, &bytes, self.archive, &mut self.rec)
            .is_ok();
        if ok {
            self.loaded_anm += 1;
        }
        ok
    }

    fn release_anm(&mut self, slot: usize) {
        self.anm.release_anm(slot);
    }

    fn execute_anm(&mut self, slot: usize, vm: &mut AnmVm, script: i32) {
        if script >= 0 {
            self.anm.execute_anm_idx_array(
                slot,
                std::slice::from_mut(vm),
                script as usize,
                &mut self.rng,
            );
        }
    }

    fn set_anm_sprite(&mut self, slot: usize, vm: &mut AnmVm, sprite: i32) {
        self.anm.set_sprite(slot, vm, sprite);
    }

    fn load_surface(&mut self, slot: usize, path: &str) -> bool {
        let Some(bytes) = self.archive.read(path).ok() else {
            return false;
        };
        let ok = self
            .anm
            .load_surface(slot, path, &bytes, &mut self.rec)
            .is_ok();
        if ok {
            self.loaded_surface += 1;
        }
        ok
    }

    fn release_surface(&mut self, slot: usize) {
        self.anm.release_surface(slot);
    }

    fn draw_surface(
        &mut self,
        slot: usize,
        rect_x: i32,
        rect_y: i32,
        rect_left: i32,
        rect_top: i32,
        width: i32,
        height: i32,
    ) {
        self.drawn_surfaces += 1;
        self.anm.copy_surface_to_backbuffer2(
            slot,
            rect_x,
            rect_y,
            rect_left,
            rect_top,
            width,
            height,
            &mut self.rec,
        );
    }

    fn draw_text(&mut self, _vm: &mut AnmVm, _color: u32, _text: &[u8]) {
        self.texts += 1;
    }

    fn execute_vm(&mut self, vm: &mut AnmVm) {
        self.anm.execute_script_with_timing(vm, &mut self.rng, 1.0, 0);
    }

    fn draw_vm(&mut self, vm: &AnmVm) {
        self.drawn_vms += 1;
        self.anm.draw_no_rotation(vm, &mut self.rec);
    }

    fn draw_square(&mut self, rect: ScreenEffectRect, color: u32) {
        self.drawn_squares += 1;
        let _ = (rect, color);
    }

    fn clear_screen(&mut self, _color: u32) {
        self.cleared += 1;
    }
}

fn case_live_ending_playback(assets: &Path, _binary: &Path) -> Result<()> {
    let data = GameData::open(assets)?;
    let mut score = ScoreData::default();
    let mut input = ReplayInputState::new();
    // Fast-forward is the native ending skip path (held 0x100 with
    // has_seen_ending set by AddedCallback).
    input.history_current = 0x100;
    let mut completed = 0usize;
    let mut total_frames = 0u32;
    let mut total_texts = 0usize;
    let mut total_music_events = 0usize;
    let mut total_fade_events = 0usize;
    let mut total_loaded_anm = 0usize;
    for character in 0..14i32 {
        let mut ending = Ending::new();
        let mut host = RealEndingHost::new(&data.archive);
        check(
            ending.added_callback(&mut host, character, 1, 0, &mut score),
            format!("ending character {character} failed to load its real script"),
        )?;
        let mut frames = 0u32;
        let mut finished = false;
        while frames < 12_000 {
            for event in ending.take_events() {
                match event {
                    EndingEvent::PlayMusic { .. } | EndingEvent::StopMusic => {
                        total_music_events += 1;
                    }
                    EndingEvent::FadeOutMusic { .. } => total_fade_events += 1,
                    EndingEvent::ReturnToTitle => {}
                }
            }
            if frames.is_multiple_of(120) {
                ending.draw(&mut host);
            }
            if !ending.update(&mut host, &input, 1.0) {
                finished = true;
                frames += 1;
                break;
            }
            frames += 1;
        }
        for event in ending.take_events() {
            match event {
                EndingEvent::PlayMusic { .. } | EndingEvent::StopMusic => total_music_events += 1,
                EndingEvent::FadeOutMusic { .. } => total_fade_events += 1,
                EndingEvent::ReturnToTitle => {}
            }
        }
        check(
            finished,
            format!("ending character {character} did not finish within {frames} frames"),
        )?;
        check(
            host.texts > 0 || host.drawn_surfaces > 0 || host.drawn_vms > 0,
            format!("ending character {character} emitted no real draws/text"),
        )?;
        check(
            host.loaded_surface > 0,
            format!("ending character {character} loaded no real background surface"),
        )?;
        total_frames += frames;
        total_texts += host.texts;
        total_loaded_anm += host.loaded_anm;
        completed += 1;
    }
    println!(
        "  endings={completed} frames={total_frames} texts={total_texts} loaded_anm={total_loaded_anm} music_events={total_music_events} fade_events={total_fade_events}"
    );
    check(completed == 14, "not all 14 character endings played")?;
    check(total_texts > 0, "ending scripts drew no text")?;
    check(total_loaded_anm > 0, "ending staff ANM was never loaded")?;
    check(
        total_music_events > 0 || total_fade_events > 0,
        "ending scripts emitted no music/fade events",
    )?;
    Ok(())
}

fn case_live_audio_output(assets: &Path, binary: &Path) -> Result<()> {
    let script = "20:1000;40:1000;60:1000;120-140:1;160:8";
    let (png, log) = run_app(
        binary,
        assets,
        "live_audio",
        195,
        Some(script),
        false,
        Some("th09::audio::audio=trace"),
    )?;
    let frame = load_png(&png)?;
    check(
        image_stats(&frame).non_black_pct > 15.0,
        "audio gameplay capture looks blank",
    )?;
    let backend = log.contains("audio: oxisound-pulse 44100 Hz");
    let title_bgm = log.contains("bgm th09_00.wav: first");
    let bgm_first_count = log.matches(": first").count();
    let select_se = log.contains("se idx 10 ");
    let pause_se = log.contains("se idx 34 ");
    let clean_shutdown = !log.contains("Reactor error") && !log.contains("Client disconnected");
    println!(
        "  audio: backend={backend} title_bgm={title_bgm} bgm_streams={bgm_first_count} se10={select_se} se34={pause_se} clean_shutdown={clean_shutdown}"
    );
    check(backend, "oxisound-pulse live output stream did not start")?;
    check(title_bgm, "real title BGM did not prebuffer/stream")?;
    check(bgm_first_count >= 2, "stage BGM did not start after title")?;
    check(select_se, "real title SOUND_SELECT playback was not invoked")?;
    check(pause_se, "real pause SOUND_PAUSE playback was not invoked")?;
    check(clean_shutdown, "PulseAudio reactor reported disconnect during shutdown")?;
    // Verify the real SE table was loaded by exercising the public audio
    // loader once in-process as well (no Pulse server required for parse).
    let data = GameData::open(assets)?;
    let mut audio = th09::audio::audio::Audio::new(th09::audio::audio::AudioConfig {
        no_audio: true,
    });
    audio.init_bgm(&data.archive, data.bgm_path.clone());
    audio.load_se(&data.archive);
    check(
        audio.bgm_track_count() == 19,
        format!("expected 19 BGM tracks, got {}", audio.bgm_track_count()),
    )?;
    Ok(())
}

type CaseFn = fn(&Path, &Path) -> Result<()>;

const CASES: [(&str, CaseFn); 8] = [
    ("live_title_fade", case_live_title_fade),
    ("live_menu_options_navigation", case_live_menu_options_navigation),
    ("live_stage1_gameplay", case_live_stage1_gameplay),
    ("live_front_dialogue", case_live_front_dialogue),
    ("live_hud_and_result_transition", case_live_hud_and_result_transition),
    ("live_replay_playback", case_live_replay_playback),
    ("live_ending_playback", case_live_ending_playback),
    ("live_audio_output", case_live_audio_output),
];

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let first = args.next().map(PathBuf::from);
    let second = args.next().map(|value| value.to_string_lossy().into_owned());
    let (assets, filter) = match first {
        Some(path) if path.exists() => (path, second),
        Some(path) => {
            eprintln!("Assets directory does not exist: {}", path.display());
            return ExitCode::from(2);
        }
        None => {
            let Some(assets) = resolve_assets() else {
                eprintln!(
                    "Missing assets directory. Pass `/path/to/th09_assets` or set TH09_ASSETS_DIR."
                );
                return ExitCode::from(2);
            };
            (assets, None)
        }
    };
    let binary = match app_binary() {
        Ok(binary) => binary,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let mut ran = 0usize;
    for (name, function) in CASES {
        if let Some(filter) = &filter
            && filter != name
        {
            continue;
        }
        ran += 1;
        println!("[{name}]");
        match function(&assets, &binary) {
            Ok(()) => println!("[{name}] PASS"),
            Err(error) => {
                eprintln!("[{name}] FAIL: {error}");
                return ExitCode::from(1);
            }
        }
    }
    if ran == 0 {
        eprintln!(
            "Unknown case `{}`; cases: {}",
            filter.as_deref().unwrap_or(""),
            CASES
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>()
                .join(", ")
        );
        return ExitCode::from(2);
    }
    println!("ALL LIVE GAMEPLAY CHECKS PASSED ({ran})");
    ExitCode::SUCCESS
}
