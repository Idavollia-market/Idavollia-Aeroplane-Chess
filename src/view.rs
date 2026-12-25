//! 棋盘公开投影与选机动作。所有棋位公开，只有当前参战席可以操作。

use alloc::{string::ToString, vec, vec::Vec};
use plugin_sdk::abi::*;
use serde_json::{Value, json};

use super::{
    route::{Leg, movable, route},
    state::{Board, Step},
};

impl Board {
    /// 各视角共用同一份已排序的公开席位表。
    pub fn seats(&self) -> Vec<PlayerSeatView> {
        self.fleets.iter().map(|f| f.seat.clone()).collect()
    }

    fn can_act(&self, viewer: &ViewerContext) -> bool {
        viewer.access == ViewerAccess::Player && self.actor() == Some(&viewer.viewer_id)
    }

    /// 按当前行动权裁剪选项，并在选机阶段把可用机号写入 Schema。
    pub fn offers(&self, viewer: &ViewerContext) -> Vec<AllowedAction> {
        if !self.can_act(viewer) {
            return vec![];
        }
        let (kind, label, schema) = match self.step {
            Step::Roll => (
                "roll",
                "掷骰",
                json!({"type":"object","properties":{},"additionalProperties":false}),
            ),
            Step::Move => {
                let numbers: Vec<_> = self.eligible().map(|i| i + 1).collect();
                (
                    "fly",
                    "出动飞机",
                    json!({"type":"object","additionalProperties":false,"required":["plane"],
                    "properties":{"plane":{"type":"integer","title":"飞机编号","enum":numbers}}}),
                )
            }
            Step::Over => return vec![],
        };
        vec![AllowedAction {
            action_type: kind.into(),
            label: label.into(),
            payload_schema: schema,
        }]
    }

    fn flight_path(&self, i: usize) -> Option<Vec<Leg>> {
        let die = self.die?;
        let fleet = self.current();
        if self.step != Step::Move || !movable(fleet.planes[i], die) {
            return None;
        }
        Some(route(fleet.planes[i], die))
    }

    fn preview(&self, i: usize) -> Option<Value> {
        let path = self.flight_path(i)?;
        let color = self.current().color;
        let destination = color.cell(i, path.last()?.to);
        let legs: Vec<_> = path.iter().map(|leg| {
            json!({"maneuver": leg.kind.title(), "location": color.cell(i, leg.to).label()})
        }).collect();
        let mut plan = json!({"cell": destination.key(), "label": destination.label(), "legs": legs});
        let hits = self.projected_returns(i);
        if hits > 0 { plan["returns"] = json!(hits); }
        plan["stops"] = json!(path.iter().map(|leg| color.cell(i, leg.to).key()).collect::<Vec<_>>());
        Some(plan)
    }

    /// 原图点选、归航进度与 AI 读取同一盘面；选机预览也由权威路线计算。
    pub fn public_state(&self) -> Value {
        let mut fleets = Vec::with_capacity(self.fleets.len());
        for (seat, fleet) in self.fleets.iter().enumerate() {
            let mut planes = Vec::with_capacity(fleet.planes.len());
            for (i, &progress) in fleet.planes.iter().enumerate() {
                let cell = fleet.color.cell(i, progress);
                let destination = if seat == self.active {
                    self.preview(i)
                } else {
                    None
                };
                let mut plane = json!({
                    "number": i + 1, "cell": cell.key(),
                    "progress": progress,
                });
                if let Some(preview) = destination {
                    plane["destination"] = preview;
                }
                planes.push(plane);
            }
            fleets.push(json!({
                "actor_id": fleet.seat.actor_id, "name": fleet.seat.display_name,
                "color": fleet.color.key(), "color_name": fleet.color.name(),
                "arrived": fleet.arrived(), "planes": planes,
            }));
        }
        let mut data = json!({
            "summary": self.summary, "die": self.die, "fleets": fleets,
            "phase_label": match self.step { Step::Roll => "掷骰", Step::Move => "选择飞机", Step::Over => "全部归航" },
            "winner": (self.step == Step::Over).then_some(&self.current().seat.actor_id),
        });
        data.as_object_mut().unwrap().retain(|_, value| {
            !value.is_null()
        });
        data
    }

    /// 棋盘沙盒已承载航线、骰面与选机；选机阶段并排挂载航线预览面板，窄屏自动纵排。
    pub fn project(&self, viewer: ViewerContext) -> ProjectedView {
        let allowed_actions = self.offers(&viewer);
        let stage = if self.step == Step::Move {
            layout(row([
                item(StageComponent::NamedSandboxPanel {
                    panel_id: "board".into(),
                })
                .width(fr(2))
                .height(auto())
                .min_width(480),
                item(StageComponent::NamedSandboxPanel {
                    panel_id: "flight_plan".into(),
                })
                .width(fr(1))
                .height(auto())
                .min_width(260)
                .max_width(380),
            ]))
        } else {
            layout(
                item(StageComponent::NamedSandboxPanel {
                    panel_id: "board".into(),
                })
                .height(auto()),
            )
        };
        let ui_directives = vec![stage];
        ProjectedView {
            room_id: self.room_id.clone(),
            viewer_id: viewer.viewer_id,
            phase: self.step.key().into(),
            phase_seq: 0,
            round_num: self.round,
            floor_mode: FloorMode::Sequential,
            active_speaker_id: self.actor().map(ToString::to_string),
            players: self.seats(),
            public_state: self.public_state(),
            private_state: json!({}),
            allowed_actions,
            ui_directives,
        }
    }
}
