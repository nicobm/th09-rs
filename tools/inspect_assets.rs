//! Developer asset inspection tool:
//! `cargo run --example inspect_assets -- [GAME_DIR]`
//!
//! Parses every supported data type in `th09.dat` and reports counts and errors.

use std::path::PathBuf;

fn main() {
    let dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("TH09_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let data = match th09::sources::GameData::open(&dir) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("open failed: {e}");
            std::process::exit(1);
        }
    };
    let archive = &data.archive;
    let names = archive.names();
    println!("th09.dat: {} entries", names.len());
    let mut by_ext = std::collections::BTreeMap::<String, usize>::new();
    for n in &names {
        let ext = n.rsplit_once('.').map_or("<none>", |(_, e)| e).to_ascii_lowercase();
        *by_ext.entry(ext).or_default() += 1;
    }
    println!("extensions: {by_ext:?}");

    let mut errors = Vec::new();
    let mut anm_files = 0usize;
    let mut anm_entries = 0usize;
    let mut anm_scripts = 0usize;
    for n in &names {
        if !n.to_ascii_lowercase().ends_with(".anm") {
            continue;
        }
        anm_files += 1;
        match archive.read(n).map_err(|e| format!("{n}: {e}")).and_then(|b| {
            th09::formats::anm::parse(&b).map_err(|e| format!("{n}: parse: {e}")).and_then(|chunks| {
                th09::formats::anm::textures(&b)
                    .map_err(|e| format!("{n}: textures: {e}"))
                    .map(|tex| (chunks, tex))
            })
        }) {
            Ok((chunks, tex)) => {
                anm_entries += chunks.len();
                anm_scripts += chunks.iter().map(|c| c.scripts.len()).sum::<usize>();
                if chunks.len() != tex.len() {
                    errors.push(format!("{n}: entry/texture mismatch"));
                }
            }
            Err(e) => errors.push(e),
        }
    }
    println!("ANM: {anm_files} files, {anm_entries} entries, {anm_scripts} scripts");

    let mut ecl_files = 0usize;
    let mut ecl_subs = 0usize;
    for n in &names {
        if !n.to_ascii_lowercase().ends_with(".ecl") {
            continue;
        }
        ecl_files += 1;
        match archive.read(n).map_err(|e| format!("{n}: {e}")).and_then(|b| {
            th09::formats::ecl::EclFile::parse(b).map_err(|e| format!("{n}: {e}"))
        }) {
            Ok(ecl) => ecl_subs += ecl.subroutine_count(),
            Err(e) => errors.push(e),
        }
    }
    println!("ECL: {ecl_files} files, {ecl_subs} subroutines");

    let mut std_files = 0usize;
    let mut std_ins = 0usize;
    for n in &names {
        if !n.to_ascii_lowercase().ends_with(".std") {
            continue;
        }
        std_files += 1;
        match archive.read(n).map_err(|e| format!("{n}: {e}")).and_then(|b| {
            th09::formats::std::parse(&b).map_err(|e| format!("{n}: {e}"))
        }) {
            Ok(std) => std_ins += std.script.len(),
            Err(e) => errors.push(e),
        }
    }
    println!("STD: {std_files} files, {std_ins} script instructions");

    let mut msg_files = 0usize;
    let mut msg_entries = 0usize;
    for n in &names {
        if !n.to_ascii_lowercase().ends_with(".msg") {
            continue;
        }
        msg_files += 1;
        match archive.read(n).map_err(|e| format!("{n}: {e}")).and_then(|b| {
            th09::formats::frontmsg::MessageFile::parse(b).map_err(|e| format!("{n}: {e}"))
        }) {
            Ok(m) => msg_entries += m.entries.len(),
            Err(e) => errors.push(e),
        }
    }
    println!("MSG: {msg_files} files, {msg_entries} table entries");

    let mut sht_files = 0usize;
    let mut sht_levels = 0usize;
    let mut sht_descriptors = 0usize;
    for n in &names {
        if !n.to_ascii_lowercase().ends_with(".sht") {
            continue;
        }
        sht_files += 1;
        match archive.read(n).map_err(|e| format!("{n}: {e}")).and_then(|b| {
            th09::formats::sht::ShtFile::parse(&b).map_err(|e| format!("{n}: {e}"))
        }) {
            Ok(sht) => {
                sht_levels += sht.levels.len();
                sht_descriptors += sht
                    .levels
                    .iter()
                    .map(|level| level.descriptors.len())
                    .sum::<usize>();
            }
            Err(e) => errors.push(e),
        }
    }
    println!("SHT: {sht_files} files, {sht_levels} power levels, {sht_descriptors} descriptors");

    match archive.read("bgm/thbgm.fmt") {
        Ok(b) => println!("thbgm.fmt: {} tracks", th09::formats::thbgm::parse_fmt(&b).len()),
        Err(e) => errors.push(format!("bgm/thbgm.fmt: {e}")),
    }

    // Parse a few representative archive members (all replay archives if present).
    for n in &names {
        let lower = n.to_ascii_lowercase();
        if lower.ends_with(".rpy") {
            match archive.read(n) {
                Ok(b) => match th09::formats::replay::Replay::parse(&b) {
                    Ok(r) => println!(
                        "replay {n}: {} diff={} streams_frames={}",
                        r.payload.player_name.iter().map(|&c| c as char).collect::<String>(),
                        r.payload.difficulty,
                        r.streams
                            .iter()
                            .flatten()
                            .flatten()
                            .map(|s| (s.inputs.len(), s.header.character_id))
                            .fold(0usize, |a, (l, _)| a + l)
                    ),
                    Err(e) => errors.push(format!("{n}: replay: {e}")),
                },
                Err(e) => errors.push(format!("{n}: read: {e}")),
            }
        }
    }

    if errors.is_empty() {
        println!("OK: all inspected assets parsed cleanly");
    } else {
        println!("{} errors:", errors.len());
        for e in &errors {
            println!("  {e}");
        }
        std::process::exit(1);
    }
}
