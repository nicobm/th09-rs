//! TH09 game logic core (platform-free), organized in the same module order
//! and layout as `Cirno-Labs/th09/src`: app/system -> main menu -> game
//! manager -> sprite engine -> stage -> player -> pl00..pl15 -> enemy scripts
//! and ECL -> bullets -> spell cards -> effects -> extra attacks -> GUI ->
//! ASCII -> screen effects -> endings -> replay -> network -> score data ->
//! sound/MIDI -> chain/timer/unsorted support.

#![forbid(unsafe_code)]

pub mod app;
pub mod mainmenu;
pub mod gamemanager;
pub mod spriteengine;
pub mod sprite;
pub mod stage;
pub mod player;
pub mod pl00;
pub mod pl01;
pub mod pl02;
pub mod pl03;
pub mod pl04;
pub mod pl05;
pub mod pl06;
pub mod pl07;
pub mod pl08;
pub mod pl09;
pub mod pl10;
pub mod pl11;
pub mod pl12;
pub mod pl13;
pub mod pl14;
pub mod pl15;
pub mod enemy;
pub mod enemyscript;
pub mod ecl;
pub mod bullet;
pub mod spellcard;
pub mod effect;
pub mod exattack;
pub mod gui;
pub mod ascii;
pub mod screeneffect;
pub mod ending;
pub mod replay;
pub mod network;
pub mod scoredat;
pub mod sound;
pub mod midi;
pub mod chain;
pub mod timer;
pub mod unsorted;
