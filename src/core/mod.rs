//! TH09 game logic core (platform-free): input/replay state, RNG, timers,
//! priority chain, vectors/angles and background camera script.

#![forbid(unsafe_code)]

pub mod anm_manager;
pub mod ascii;
pub mod anmvm;
pub mod background;
pub mod bullet;
pub mod card_attack;
pub mod chain;
pub mod config;
pub mod ecl_runtime;
pub mod ecl_vm;
pub mod effect;
pub mod enemy_manager;
pub mod enemy_timeline;
pub mod ending;
pub mod etama;
pub mod ex_attack;
pub mod fmath;
pub mod front_manager;
pub mod front_message;
pub mod front_side;
pub mod game;
pub mod game_manager;
pub mod gameplay;
pub mod input;
pub mod matrix;
pub mod player;
pub mod replay_runtime;
pub mod rng;
pub mod screen_effect;
pub mod stage_background;
pub mod supervisor;
pub mod supervisor_network;
pub mod timer;
pub mod title;
pub mod types;
