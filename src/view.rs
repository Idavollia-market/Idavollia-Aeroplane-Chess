//! 棋盘公开投影、选机动作与标准牌桌。所有棋位公开，只有当前参战席可以操作。

use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use plugin_sdk::abi::*;
use serde_json::{Value, json};

use super::{
    route::{Cell, Leg, movable, route},
    state::{Board, Fleet, Step},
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
        Some(json!({"cell": destination.key(), "label": destination.label(), "legs": legs}))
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
                planes.push(json!({
                    "number": i + 1, "id": fleet.plane_id(i), "cell": cell.key(),
                    "location": cell.label(), "progress": progress,
                    "destination": destination,
                }));
            }
            fleets.push(json!({
                "actor_id": fleet.seat.actor_id, "name": fleet.seat.display_name,
                "color": fleet.color.key(), "color_name": fleet.color.name(),
                "arrived": fleet.arrived(), "planes": planes,
            }));
        }
        json!({
            "summary": self.summary, "die": self.die, "fleets": fleets,
            "phase_label": match self.step { Step::Roll => "掷骰", Step::Move => "选择飞机", Step::Over => "全部归航" },
            "winner": (self.step == Step::Over).then_some(&self.current().seat.actor_id),
        })
    }

    /// 挂载沙盒的同时提供标准牌桌；只有实际能行动的席位收到操作栏。
    pub fn project(&self, viewer: ViewerContext) -> ProjectedView {
        let allowed_actions = self.offers(&viewer);
        let mut children = Vec::new();
        if self.step == Step::Move {
            children.push(UiDirective::NamedSandboxPanel {
                panel_id: "flight_plan".into(),
            });
        }
        children.push(self.table(&viewer));
        if !allowed_actions.is_empty() {
            children.push(UiDirective::ActionBar);
        }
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
            ui_directives: vec![
                UiDirective::NamedSandboxPanel {
                    panel_id: "board".into(),
                },
                UiDirective::Row { children },
            ],
        }
    }

    fn table(&self, viewer: &ViewerContext) -> UiDirective {
        let mut zones = Vec::new();
        if self.step == Step::Move && self.can_act(viewer) {
            let fleet = self.current();
            let choices = fleet
                .planes
                .iter()
                .enumerate()
                .filter_map(|(i, &progress)| {
                    let path = self.flight_path(i)?;
                    let destination = fleet.color.cell(i, path.last()?.to);
                    let from = fleet.color.cell(i, progress);
                    Some(TableCard {
                        instance_id: Some(fleet.plane_id(i)),
                        asset_id: fleet.color.key().into(),
                        alt: fleet.plane_name(i),
                        caption: Some(format!("{} 号 → {}", i + 1, location_name(destination))),
                        detail: Some(format!("{} → {}", from.label(), destination.label())),
                        detail_placement: None,
                        face_down: false,
                        pick: Some(TablePick {
                            action_type: "fly".into(),
                            field: "plane".into(),
                            value: json!(i + 1),
                            requires: vec![],
                            target_ids: vec![],
                            primary: true,
                            await_drop: None,
                            hint: None,
                            confirm: Some(false),
                        }),
                    })
                })
                .collect();
            zones.push(zone("fleet", TableSlot::Choices, "选择出动飞机", choices));
        }
        if let Some(d) = self.die {
            let die_card = TableCard {
                instance_id: Some("die".into()),
                asset_id: format!("die_{d}"),
                alt: format!("骰面 {d}"),
                caption: Some(format!("{d} 点")),
                detail: None,
                detail_placement: None,
                face_down: false,
                pick: None,
            };
            zones.push(zone("dice", TableSlot::Center, "骰面", vec![die_card]));
        }
        UiDirective::TableScene {
            center_note: None,
            seats: self.fleets.iter().map(table_seat).collect(),
            zones,
        }
    }
}

fn location_name(cell: Cell) -> String {
    match cell {
        Cell::Hangar(..) => "机库".into(),
        Cell::Apron(_) => "起飞坪".into(),
        Cell::Ring(n) => format!("航线 {}", n + 1),
        Cell::Home(_, 6) => "终点".into(),
        Cell::Home(_, n) => format!("内道 {n}"),
    }
}

/// 将同格机号合并在席位内，缺少本地贴图的房客也能读出全桌位置。
fn table_seat(fleet: &Fleet) -> TableSeat {
    let mut groups: BTreeMap<i8, String> = BTreeMap::new();
    for (number, progress) in ['①', '②', '③', '④'].into_iter().zip(fleet.planes) {
        groups.entry(progress).or_default().push(number);
    }
    let badges = groups
        .into_iter()
        .map(|(progress, numbers)| {
            let position = fleet.color.cell(0, progress);
            TableBadge {
                label: format!("{numbers} {}", location_name(position)),
                tone: if matches!(position, Cell::Home(_, 6)) {
                    BadgeTone::Success
                } else {
                    BadgeTone::Neutral
                },
            }
        })
        .collect();
    TableSeat {
        actor_id: fleet.seat.actor_id.clone(),
        status: format!("{}方 · 归航 {}/4", fleet.color.name(), fleet.arrived()),
        badges,
        dimmed: false,
        concealed: 0,
        back_asset: None,
        token_asset: Some(fleet.color.key().into()),
        shown: vec![],
        tokens: None,
    }
}

fn zone(id: &str, slot: TableSlot, label: &str, cards: Vec<TableCard>) -> TableZone {
    TableZone {
        id: id.into(),
        slot,
        label: label.into(),
        when_field: None,
        count: None,
        order_field: None,
        cards,
        drops: None,
        tokens: None,
    }
}
