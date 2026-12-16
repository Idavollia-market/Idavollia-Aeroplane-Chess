//! 飞行棋 Track B 插件入口。宿主持有权威状态和随机流，每次调用只裁决或投影当前一帧。

#![cfg_attr(not(test), no_std)]
extern crate alloc;
#[cfg(not(test))]
extern crate std;

mod presentation;
mod route;
mod state;
#[cfg(test)]
mod tests;
mod view;

use alloc::{collections::BTreeSet, string::ToString, vec, vec::Vec};
use plugin_sdk::{AtpPlugin, PluginRng, abi::*, export_plugin};
use serde_json::{Value, json};
use state::{Board, event};

/// 承接引擎的开局、动作、裁剪投影与终局判定。
#[derive(Default)]
pub struct AeroplaneChess;

fn decode(data: Value) -> Result<Board, AbiError> {
    serde_json::from_value(data).map_err(|e| AbiError::new("invalid_state", e.to_string()))
}

fn encode(board: &Board) -> Result<Value, AbiError> {
    serde_json::to_value(board).map_err(|e| AbiError::new("state_encode", e.to_string()))
}

impl AtpPlugin for AeroplaneChess {
    fn init_game(
        &self,
        mut input: InitGameInput,
        _: &mut impl PluginRng,
    ) -> Result<InitGameOutput, AbiError> {
        input.players.retain(|p| p.player_type != PlayerType::Gm);
        input.players.sort_by_key(|p| p.seat_no);
        let ids: BTreeSet<_> = input.players.iter().map(|p| &p.id).collect();
        if !(2..=4).contains(&input.players.len())
            || ids.len() != input.players.len()
            || input.players.iter().any(|p| {
                p.seat_no == 0
                    || p.id.trim().is_empty()
                    || p.display_name.trim().is_empty()
                    || p.player_type == PlayerType::Npc
            })
            || input
                .players
                .windows(2)
                .any(|p| p[0].seat_no == p[1].seat_no)
        {
            return Err(AbiError::new(
                "invalid_players",
                "需要 2 至 4 名玩家，每位须具有唯一标识、正座号及非空昵称",
            ));
        }
        let seats: Vec<_> = input
            .players
            .into_iter()
            .map(|p| PlayerSeatView {
                actor_id: p.id,
                seat_no: p.seat_no,
                display_name: p.display_name,
            })
            .collect();
        let identities = seats
            .iter()
            .map(|s| {
                (
                    s.actor_id.clone(),
                    PlayerIdentity {
                        role_id: None,
                        team_id: None,
                    },
                )
            })
            .collect();
        let board = Board::new(input.room_id, seats);
        Ok(InitGameOutput {
            state: PluginState {
                data: encode(&board)?,
                phase: board.phase(),
                identities,
            },
            events: vec![event(
                "game_created",
                None,
                json!({"summary":board.summary}),
            )],
        })
    }

    fn validate_action(&self, input: ValidateActionInput) -> Result<ValidationResult, AbiError> {
        let board = decode(input.state)?;
        Ok(match board.parse(&input.actor_id, &input.action) {
            Ok(_) => ValidationResult::Valid,
            Err(message) => ValidationResult::Invalid {
                code: "illegal_action".into(),
                message: message.into(),
                hint: None,
            },
        })
    }

    fn apply_action(
        &self,
        input: ApplyActionInput,
        rng: &mut impl PluginRng,
    ) -> Result<ApplyActionOutput, AbiError> {
        let mut state = input.state;
        let mut board = decode(state.data)?;
        let command = board
            .parse(&input.actor_id, &input.action)
            .map_err(|m| AbiError::new("illegal_action", m))?;
        let events = board.execute(command, rng);
        let phase = board.phase();
        let reenter_phase = phase.name == state.phase.name
            && phase.round_num == state.phase.round_num
            && phase.active_speaker_id != state.phase.active_speaker_id;
        state.phase = phase;
        state.data = encode(&board)?;
        Ok(ApplyActionOutput {
            state,
            events,
            reenter_phase,
        })
    }

    fn project_view(&self, input: ProjectViewInput) -> Result<ProjectedView, AbiError> {
        Ok(decode(input.state.data)?.project(input.viewer))
    }

    fn project_presentation(
        &self,
        input: ProjectPresentationInput,
    ) -> Result<Option<Presentation>, AbiError> {
        Ok(presentation::project(&input.step_events))
    }

    fn extract_agent_context(&self, input: ExtractAgentContextInput) -> Result<Value, AbiError> {
        let board = decode(input.state.data)?;
        Ok(json!({
            "phase":board.step.key(),"round_num":board.round,"viewer_id":input.viewer.viewer_id,
            "players":board.seats(),"public_state":board.public_state(),"private_state":{},
            "active_speaker_id":board.actor(),"allowed_actions":board.offers(&input.viewer),
        }))
    }

    fn check_victory(&self, input: CheckVictoryInput) -> Result<Option<VictoryResult>, AbiError> {
        Ok(decode(input.state)?.victory())
    }

    fn get_fallback_action(
        &self,
        input: FallbackActionInput,
    ) -> Result<Option<GameAction>, AbiError> {
        Ok(decode(input.state.data)?.fallback(&input.actor_id))
    }
}

export_plugin!(AeroplaneChess);
