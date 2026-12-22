//! Per-side `CardAttack` state, callback-row dispatch and presentation VM
//! updates. Host-side enemy spawn, background transition, front HUD and audio
//! effects are emitted as typed [`CardAttackEvent`] values.

use crate::core::sprite::AnmVm;
use crate::core::gamemanager::GameManagerState;
use crate::core::player::{PlayerRenderOrigin, PlayerState};
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::Float3;
use crate::formats::sjis::SjisString;

pub const CARD_ATTACK_CALLBACK_ROWS: usize = 9;
pub const SOUND_CAT: i32 = 14;
pub const SOUND_BULLET_0_LOUD: i32 = 23;
pub const SOUND_CAT_LOUD: i32 = 53;
pub const CARD_ATTACK_PRESENTATION_COLOR: u32 = 0x00FF_FFFE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardAttackVmTarget {
    Main(usize),
    Secondary(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum CardAttackEvent {
    SpawnFromCardAttack {
        side: usize,
        subroutine: i32,
        position: Float3,
        life: i32,
        defeat_token_type: i8,
        score: i32,
        mirror_movement_x: i32,
    },
    SetAndExecutePresentationScript {
        target: CardAttackVmTarget,
        script: i32,
    },
    SetMainScript {
        side: usize,
        target: CardAttackVmTarget,
        script: i32,
    },
    SetPresentationSprite {
        target: CardAttackVmTarget,
        sprite: i32,
    },
    SetTextSprite {
        target: CardAttackVmTarget,
        sprite: i32,
    },
    DrawCenteredText {
        target: CardAttackVmTarget,
        color: u32,
        text: SjisString,
    },
    ExecuteMainVmScript {
        target: CardAttackVmTarget,
    },
    PlaySound {
        id: i32,
        pan: i32,
    },
    SetBackgroundTransition {
        side: usize,
        mode: i32,
        frames: i32,
    },
    ClearSpellBackgroundState {
        side: usize,
    },
    ExecuteFrontAuxScript {
        side: usize,
        vm_index: usize,
        script: i32,
    },
    ForceKillOpponentCategory3 {
        side: usize,
    },
    EndCallback {
        side: usize,
        secondary: bool,
        frees_1364: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardAttack {
    pub side_index: usize,
    pub timer98: ZunTimer,
    pub primary_presentation_counter_a4: i32,
    pub secondary_presentation_counter_a8: i32,
    pub main_vms: [AnmVm; 2],
    pub secondary_vms: [AnmVm; 5],
    pub primary_row: usize,
    pub primary_class: i32,
    pub primary_value: i32,
    pub secondary_row: usize,
    pub secondary_class: i32,
    pub secondary_value: i32,
    pub primary_update_active: bool,
    pub primary_draw_active: bool,
    pub primary_end_active: bool,
    pub secondary_update_active: bool,
    pub secondary_draw_active: bool,
    pub secondary_end_active: bool,
    pub extra_1360_active: bool,
    pub extra_1364_active: bool,
    pub text18: SjisString,
    pub pending_centered_text: Option<(u32, SjisString)>,
    pub resource_ready: bool,
    pub events: Vec<CardAttackEvent>,
}

impl CardAttack {
    pub fn new(side_index: usize) -> Self {
        Self {
            side_index,
            timer98: ZunTimer::new(),
            primary_presentation_counter_a4: 0,
            secondary_presentation_counter_a8: 0,
            main_vms: [AnmVm::default(), AnmVm::default()],
            secondary_vms: std::array::from_fn(|_| AnmVm::default()),
            primary_row: 0,
            primary_class: 0,
            primary_value: 0,
            secondary_row: 0,
            secondary_class: 0,
            secondary_value: 0,
            primary_update_active: false,
            primary_draw_active: false,
            primary_end_active: false,
            secondary_update_active: false,
            secondary_draw_active: false,
            secondary_end_active: false,
            extra_1360_active: false,
            extra_1364_active: false,
            text18: SjisString::default(),
            pending_centered_text: None,
            resource_ready: false,
            events: Vec::new(),
        }
    }

    /// `CardAttack::RefreshResource`.
    pub fn refresh_resource(&mut self) {
        self.resource_ready = true;
    }

    fn run_end_callback(&mut self, row: usize, secondary: bool) {
        let frees_1364 = row % 3 == 2;
        if frees_1364 {
            self.extra_1364_active = false;
        } else {
            self.extra_1360_active = false;
        }
        self.events.push(CardAttackEvent::EndCallback {
            side: self.side_index,
            secondary,
            frees_1364,
        });
    }

    fn begin_callback(&mut self, row: usize) {
        let subroutine = (row % 3) as i32;
        let (life, score) = match subroutine {
            0 => (30, 1000),
            1 => (30, 10_000),
            _ => (1400, 1000),
        };
        if subroutine == 2 {
            self.extra_1364_active = true;
        } else {
            self.extra_1360_active = true;
        }
        self.events.push(CardAttackEvent::SpawnFromCardAttack {
            side: self.side_index,
            subroutine,
            position: Float3::default(),
            life,
            defeat_token_type: -2,
            score,
            mirror_movement_x: 0,
        });
    }

    /// `CardAttack::StartAttack`.
    #[allow(clippy::too_many_arguments)]
    pub fn start_attack(
        &mut self,
        callback_row: usize,
        attack_class: i32,
        value: i32,
        text: SjisString,
        side_player: &mut PlayerState,
        other_player: &mut PlayerState,
        game_manager: &mut GameManagerState,
        side_has_category3: bool,
        other_has_category3: bool,
    ) {
        let row = callback_row.min(CARD_ATTACK_CALLBACK_ROWS - 1);
        let display_value = if attack_class < 2 {
            other_player.header.state7c
        } else {
            other_player.header.state80
        };
        game_manager.subtract_saturating_ex_gauge_bonus(500);
        if attack_class == 2 {
            if side_has_category3 {
                return;
            }
            if other_has_category3 {
                self.events.push(CardAttackEvent::ForceKillOpponentCategory3 {
                    side: 1usize.saturating_sub(self.side_index),
                });
                other_player.header.state94 =
                    other_player.header.state94.wrapping_add(1);
            }
            other_player.header.state90 = other_player.header.state90.wrapping_add(1);
            if self.secondary_update_active {
                self.run_end_callback(self.secondary_row, true);
                self.secondary_update_active = false;
                self.secondary_draw_active = false;
                self.secondary_end_active = false;
            }
            self.secondary_row = row;
            self.secondary_value = value;
            self.secondary_presentation_counter_a8 = 1;
            self.secondary_class = 2;
            self.text18 = text;
            self.begin_callback(row);
            self.secondary_update_active = true;
            self.secondary_draw_active = false;
            self.secondary_end_active = true;
            if other_player.header.state80 < 16 {
                other_player.header.state80 = other_player.header.state80.wrapping_add(1);
            }
            if side_player.header.state80 < 16 {
                side_player.header.state80 = side_player.header.state80.wrapping_add(1);
            }
            self.events.push(CardAttackEvent::PlaySound {
                id: SOUND_CAT_LOUD,
                pan: 0,
            });
        } else {
            if self.primary_update_active {
                self.run_end_callback(self.primary_row, false);
                self.primary_update_active = false;
                self.primary_draw_active = false;
                self.primary_end_active = false;
            }
            self.primary_row = row;
            self.primary_presentation_counter_a4 = 1;
            self.primary_value = value;
            self.primary_class = attack_class;
            self.text18 = text;
            other_player.header.state8c = other_player.header.state8c.wrapping_add(1);
            self.begin_callback(row);
            self.primary_update_active = true;
            self.primary_draw_active = false;
            self.primary_end_active = true;
            if other_player.header.state7c < 16 {
                other_player.header.state7c = other_player.header.state7c.wrapping_add(1);
            }
            self.events.push(CardAttackEvent::PlaySound {
                id: SOUND_CAT,
                pan: 0,
            });
        }

        for (index, script) in (30..=34).enumerate() {
            self.events
                .push(CardAttackEvent::SetAndExecutePresentationScript {
                    target: CardAttackVmTarget::Secondary(index),
                    script,
                });
        }
        self.events.push(CardAttackEvent::SetPresentationSprite {
            target: CardAttackVmTarget::Secondary(3),
            sprite: display_value / 10 + 25,
        });
        self.events.push(CardAttackEvent::SetPresentationSprite {
            target: CardAttackVmTarget::Secondary(4),
            sprite: display_value % 10 + 25,
        });
        self.events.push(CardAttackEvent::SetPresentationSprite {
            target: CardAttackVmTarget::Secondary(2),
            sprite: attack_class + 21,
        });
        game_manager.transition_bits |= 1u32 << self.side_index;
        self.timer98.set_current(0);
        let other_side = 1usize.saturating_sub(self.side_index);
        self.events.push(CardAttackEvent::SetBackgroundTransition {
            side: self.side_index,
            mode: 1,
            frames: 30,
        });
        self.events.push(CardAttackEvent::SetBackgroundTransition {
            side: other_side,
            mode: 2,
            frames: 30,
        });
        let base = other_player.table_values[0];
        if self.side_index == 1 {
            self.events.push(CardAttackEvent::ExecuteFrontAuxScript {
                side: other_side,
                vm_index: 0,
                script: base,
            });
            self.events.push(CardAttackEvent::ExecuteFrontAuxScript {
                side: other_side,
                vm_index: 1,
                script: base.wrapping_add(1),
            });
        } else {
            self.events.push(CardAttackEvent::ExecuteFrontAuxScript {
                side: other_side,
                vm_index: 0,
                script: base.wrapping_add(2),
            });
            self.events.push(CardAttackEvent::ExecuteFrontAuxScript {
                side: other_side,
                vm_index: 1,
                script: base.wrapping_add(3),
            });
        }
    }

    fn emit_presentation_text(&mut self) {
        self.events
            .push(CardAttackEvent::SetAndExecutePresentationScript {
                target: CardAttackVmTarget::Main(0),
                script: self.side_index as i32 + 18,
            });
        self.events.push(CardAttackEvent::SetTextSprite {
            target: CardAttackVmTarget::Main(1),
            sprite: self.side_index as i32 + 4,
        });
        self.main_vms[1].scale.x = 1.0;
        self.main_vms[1].scale.y = 1.0;
        self.events.push(CardAttackEvent::DrawCenteredText {
            target: CardAttackVmTarget::Main(1),
            color: CARD_ATTACK_PRESENTATION_COLOR,
            text: self.text18.clone(),
        });
    }

    /// `CardAttack::OnUpdate`.
    pub fn update(
        &mut self,
        game_manager: &mut GameManagerState,
        side_has_category3: bool,
        framerate_multiplier: f32,
    ) -> i32 {
        if self.primary_presentation_counter_a4 >= 2 {
            if !self.secondary_update_active && self.primary_update_active {
                self.emit_presentation_text();
            }
            self.primary_presentation_counter_a4 = 0;
        }
        if self.secondary_presentation_counter_a8 >= 2 {
            if self.secondary_update_active {
                self.emit_presentation_text();
            }
            self.secondary_presentation_counter_a8 = 0;
        }
        if game_manager.transition_bits != 0 && self.timer98.current > 30 {
            game_manager.transition_bits &= !(1u32 << self.side_index);
        }
        if self.primary_update_active {
            let finished = if self.primary_row % 3 == 2 {
                !side_has_category3
            } else {
                self.timer98.current > 192
            };
            if finished {
                if !self.secondary_update_active {
                    self.main_vms[0].flags &= !2;
                }
                self.run_end_callback(self.primary_row, false);
                self.primary_update_active = false;
                self.primary_draw_active = false;
                self.primary_end_active = false;
            }
        }
        if self.secondary_update_active {
            let finished = if self.secondary_row % 3 == 2 {
                !side_has_category3
            } else {
                self.timer98.current > 192
            };
            if finished {
                self.main_vms[0].flags &= !2;
                self.run_end_callback(self.secondary_row, true);
                self.secondary_update_active = false;
                self.secondary_draw_active = false;
                self.secondary_end_active = false;
                self.events.push(CardAttackEvent::PlaySound {
                    id: SOUND_BULLET_0_LOUD,
                    pan: 0,
                });
                self.events
                    .push(CardAttackEvent::ClearSpellBackgroundState {
                        side: self.side_index,
                    });
            }
        }
        self.events.push(CardAttackEvent::ExecuteMainVmScript {
            target: CardAttackVmTarget::Main(0),
        });
        for index in 0..5 {
            self.events.push(CardAttackEvent::ExecuteMainVmScript {
                target: CardAttackVmTarget::Secondary(index),
            });
        }
        self.timer98.tick(framerate_multiplier);
        1
    }

    pub fn vm_mut(&mut self, target: CardAttackVmTarget) -> Option<&mut AnmVm> {
        match target {
            CardAttackVmTarget::Main(index) => self.main_vms.get_mut(index),
            CardAttackVmTarget::Secondary(index) => self.secondary_vms.get_mut(index),
        }
    }

    /// Prepare main/secondary presentation VM transforms for the draw pass.
    pub fn prepare_draw(&mut self, game_manager: &GameManagerState, origin: PlayerRenderOrigin) {
        if self.main_vms[0].flags & 2 != 0 {
            let main_pos2 = self.main_vms[0].pos2;
            let color = self.main_vms[0].color1;
            let flags = self.main_vms[0].flags;
            let pos = Float3::new(
                game_manager.transform_popup_x(origin.x, main_pos2.x),
                game_manager.transform_popup_y(origin.y, main_pos2.y),
                0.0,
            );
            self.main_vms[0].pos = pos;
            self.main_vms[1].pos = pos;
            self.main_vms[1].pos.y += 10.0;
            self.main_vms[1].color1 = color;
            self.main_vms[1].flags = flags;
        }
        for secondary in &mut self.secondary_vms {
            if secondary.flags & 2 != 0 {
                secondary.pos = Float3::new(
                    game_manager.transform_popup_x(origin.x, secondary.pos2.x),
                    game_manager.transform_popup_y(origin.y, secondary.pos2.y),
                    0.0,
                );
            }
        }
    }

    /// `CardAttack::Destroy` callback cleanup.
    pub fn destroy(&mut self) {
        if self.primary_end_active {
            self.run_end_callback(self.primary_row, false);
        }
        if self.secondary_end_active {
            self.run_end_callback(self.secondary_row, true);
        }
        self.primary_update_active = false;
        self.primary_draw_active = false;
        self.primary_end_active = false;
        self.secondary_update_active = false;
        self.secondary_draw_active = false;
        self.secondary_end_active = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn players() -> (PlayerState, PlayerState, GameManagerState) {
        let gm = GameManagerState::default();
        let side = PlayerState::new(0, 0, 0);
        let other = PlayerState::new(1, 0, 0);
        (side, other, gm)
    }

    #[test]
    fn primary_attack_starts_spawns_enemy_presentation_and_expires_after_192() {
        let (mut side, mut other, mut gm) = players();
        gm.ex_gauge_bonus = 700;
        other.table_values[0] = 10;
        other.header.state7c = 3;
        let mut attack = CardAttack::new(0);
        attack.start_attack(
            1,
            0,
            0,
            SjisString(b"mode0".to_vec()),
            &mut side,
            &mut other,
            &mut gm,
            false,
            false,
        );
        assert_eq!(gm.ex_gauge_bonus, 200);
        assert_eq!(gm.transition_bits, 1);
        assert_eq!(other.header.state7c, 4);
        assert_eq!(other.header.state8c, 1);
        assert_eq!(attack.timer98.current, 0);
        assert!(attack.primary_update_active);
        assert!(attack.primary_end_active);
        assert!(!attack.primary_draw_active);
        assert!(attack.extra_1360_active);
        assert!(!attack.extra_1364_active);
        assert!(attack.events.iter().any(|e| matches!(
            e,
            CardAttackEvent::SpawnFromCardAttack {
                side: 0,
                subroutine: 1,
                life: 30,
                defeat_token_type: -2,
                score: 10_000,
                ..
            }
        )));
        assert!(attack.events.contains(&CardAttackEvent::PlaySound {
            id: SOUND_CAT,
            pan: 0
        }));
        assert!(attack.events.contains(&CardAttackEvent::SetPresentationSprite {
            target: CardAttackVmTarget::Secondary(2),
            sprite: 21,
        }));
        assert!(attack.events.contains(&CardAttackEvent::SetBackgroundTransition {
            side: 0,
            mode: 1,
            frames: 30,
        }));
        assert!(attack.events.contains(&CardAttackEvent::SetBackgroundTransition {
            side: 1,
            mode: 2,
            frames: 30,
        }));
        assert!(attack.events.contains(&CardAttackEvent::ExecuteFrontAuxScript {
            side: 1,
            vm_index: 1,
            script: 13,
        }));

        attack.events.clear();
        attack.update(&mut gm, false, 1.0);
        assert_eq!(attack.primary_presentation_counter_a4, 1);
        assert!(attack.events.iter().any(|e| matches!(
            e,
            CardAttackEvent::ExecuteMainVmScript {
                target: CardAttackVmTarget::Main(0)
            }
        )));
        // timer98 becomes 1; still active; then jump past 192 and finish.
        attack.timer98.set_current(193);
        attack.events.clear();
        attack.update(&mut gm, false, 1.0);
        assert!(!attack.primary_update_active);
        assert!(!attack.primary_end_active);
        assert!(!attack.extra_1360_active);
        assert!(attack.events.iter().any(|e| matches!(
            e,
            CardAttackEvent::EndCallback {
                secondary: false,
                frees_1364: false,
                ..
            }
        )));
    }

    #[test]
    fn secondary_attack_requires_no_side_category3_and_ends_on_no_category3() {
        let (mut side, mut other, mut gm) = players();
        other.table_values[0] = 2;
        other.header.state80 = 1;
        side.header.state80 = 1;
        let mut attack = CardAttack::new(1);
        attack.start_attack(
            2,
            2,
            0,
            SjisString(b"mode2".to_vec()),
            &mut side,
            &mut other,
            &mut gm,
            true,
            false,
        );
        assert_eq!(attack.events.len(), 0);
        assert_eq!(gm.ex_gauge_bonus, 0);
        assert_eq!(other.header.state80, 1);

        attack.start_attack(
            2,
            2,
            0,
            SjisString(b"mode2".to_vec()),
            &mut side,
            &mut other,
            &mut gm,
            false,
            true,
        );
        assert_eq!(gm.transition_bits, 2);
        assert_eq!(other.header.state80, 2);
        assert_eq!(side.header.state80, 2);
        assert_eq!(other.header.state90, 1);
        assert_eq!(other.header.state94, 1);
        assert_eq!(attack.secondary_presentation_counter_a8, 1);
        assert!(attack.secondary_update_active);
        assert!(attack.extra_1364_active);
        assert!(attack.events.contains(&CardAttackEvent::ForceKillOpponentCategory3 { side: 0 }));
        assert!(attack.events.contains(&CardAttackEvent::PlaySound {
            id: SOUND_CAT_LOUD,
            pan: 0
        }));
        assert!(attack.events.iter().any(|e| matches!(
            e,
            CardAttackEvent::ExecuteFrontAuxScript {
                side: 0,
                vm_index: 0,
                script: 2,
            }
        )));
        attack.events.clear();
        attack.update(&mut gm, true, 1.0);
        assert!(attack.secondary_update_active);
        attack.update(&mut gm, false, 1.0);
        assert!(!attack.secondary_update_active);
        assert!(!attack.extra_1364_active);
        assert!(attack.events.contains(&CardAttackEvent::PlaySound {
            id: SOUND_BULLET_0_LOUD,
            pan: 0
        }));
        assert!(attack.events.contains(&CardAttackEvent::ClearSpellBackgroundState { side: 1 }));
    }

    #[test]
    fn presentation_text_and_draw_transform_follow_second_frame() {
        let (mut side, mut other, mut gm) = players();
        let mut attack = CardAttack::new(0);
        attack.start_attack(
            0,
            0,
            0,
            SjisString(b"text".to_vec()),
            &mut side,
            &mut other,
            &mut gm,
            false,
            false,
        );
        attack.events.clear();
        attack.primary_presentation_counter_a4 = 2;
        attack.primary_update_active = false;
        // counter resets without emitting when no primary update; then trigger
        // the real path by re-arming with a secondary-free active attack.
        attack.update(&mut gm, false, 1.0);
        assert_eq!(attack.primary_presentation_counter_a4, 0);
        assert!(!attack.events.iter().any(|e| matches!(e, CardAttackEvent::DrawCenteredText { .. })));

        let mut attack = CardAttack::new(0);
        attack.primary_update_active = true;
        attack.primary_row = 0;
        attack.primary_presentation_counter_a4 = 2;
        attack.text18 = SjisString(b"hello".to_vec());
        attack.events.clear();
        attack.update(&mut gm, false, 1.0);
        assert!(attack.events.contains(&CardAttackEvent::DrawCenteredText {
            target: CardAttackVmTarget::Main(1),
            color: CARD_ATTACK_PRESENTATION_COLOR,
            text: SjisString(b"hello".to_vec()),
        }));

        attack.main_vms[0].flags |= 2;
        attack.secondary_vms[0].flags |= 2;
        attack.main_vms[0].pos2 = Float3::new(10.0, 20.0, 0.0);
        attack.secondary_vms[0].pos2 = Float3::new(30.0, 40.0, 0.0);
        attack.prepare_draw(&gm, PlayerRenderOrigin::default());
        assert_eq!(attack.main_vms[0].pos.x, 10.0 - gm.coordinate_offset_x);
        assert_eq!(attack.main_vms[1].pos.y, 30.0);
        assert_eq!(attack.secondary_vms[0].pos.y, 40.0);
    }
}
