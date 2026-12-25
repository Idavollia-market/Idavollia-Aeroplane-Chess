//! 飞行棋局面与回合裁决。验证行动席及飞机编号，结算起飞、跳格、撞机、折返与胜负。

use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use plugin_sdk::{PluginRng, abi::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::route::{Cell, Color, FINISH, HANGAR, Maneuver, movable, route};

/// 一个席位的四架飞机，按固定机号保存各自相对本色起飞坪的进度。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Fleet {
    pub seat: PlayerSeatView,
    pub color: Color,
    pub planes: [i8; 4],
}

impl Fleet {
    /// 已抵达终点的飞机数，也是该席位的公开成绩。
    pub fn arrived(&self) -> usize {
        self.planes.iter().filter(|&&p| p == FINISH).count()
    }

    /// 供沙盒与演出跨帧追踪同一架飞机。
    pub fn plane_id(&self, index: usize) -> String {
        format!("{}-{}", self.color.key(), index + 1)
    }

    /// 玩家看到的机号从一开始。
    pub fn plane_name(&self, index: usize) -> String {
        format!("{}方 {} 号机", self.color.name(), index + 1)
    }
}

/// 一次行动由掷骰与选机两个阶段组成，轮空可直接交棒。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Step {
    Roll,
    Move,
    Over,
}

impl Step {
    /// 与界面声明中的阶段名一致。
    pub fn key(self) -> &'static str {
        match self {
            Self::Roll => "roll",
            Self::Move => "move",
            Self::Over => "over",
        }
    }
}

/// 宿主在动作之间保存的完整盘面。骰面在换席后保留供全桌查看。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Board {
    pub room_id: String,
    pub fleets: Vec<Fleet>,
    pub active: usize,
    pub round: u32,
    pub step: Step,
    pub die: Option<u8>,
    pub summary: String,
}

/// 该游戏的棋位、骰面与移动路线都是公开信息。
pub(super) fn event(kind: &str, actor: Option<&str>, payload: Value) -> NewEvent {
    NewEvent {
        event_type: kind.into(),
        actor_id: actor.map(ToString::to_string),
        payload,
        visibility: VisibilityScope::Public,
    }
}

/// 经过席位、阶段与机号校验的动作。
pub(super) enum Command {
    Roll,
    Fly(usize),
}

impl Board {
    /// 从已清洗并排序的席位布置机队，双人局使用对角机库。
    pub fn new(room_id: String, seats: Vec<PlayerSeatView>) -> Self {
        let colors: &[Color] = if seats.len() == 2 {
            &[Color::Yellow, Color::Red]
        } else {
            &Color::CLOCKWISE
        };
        let fleets: Vec<_> = seats
            .into_iter()
            .zip(colors)
            .map(|(seat, &color)| Fleet {
                seat,
                color,
                planes: [HANGAR; 4],
            })
            .collect();
        let summary = format!("{}执黄先行，请掷骰。", fleets[0].seat.display_name);
        Self {
            room_id,
            fleets,
            active: 0,
            round: 1,
            step: Step::Roll,
            die: None,
            summary,
        }
    }

    /// 终局仍保留最后行动的机队以供结算。
    pub fn current(&self) -> &Fleet {
        &self.fleets[self.active]
    }

    /// 对局结束后收回行动权。
    pub fn actor(&self) -> Option<&str> {
        (self.step != Step::Over).then(|| self.current().seat.actor_id.as_str())
    }

    /// 生成宿主调度本阶段所需的轮次和行动席。
    pub fn phase(&self) -> Phase {
        Phase {
            name: self.step.key().into(),
            round_num: self.round,
            floor_mode: FloorMode::Sequential,
            active_speaker_id: self.actor().map(ToString::to_string),
        }
    }

    /// 枚举本次掷骰可以选择的飞机，动作校验和两种界面共用此集合。
    pub fn eligible(&self) -> impl Iterator<Item = usize> + '_ {
        self.current()
            .planes
            .iter()
            .enumerate()
            .filter_map(|(i, &from)| {
                (self.step == Step::Move && self.die.is_some_and(|d| movable(from, d))).then_some(i)
            })
    }

    /// 客户端只可选机或请求掷骰，骰面与落点由引擎裁决。
    pub fn parse(&self, actor: &str, action: &GameAction) -> Result<Command, &'static str> {
        if self.actor() != Some(actor) {
            return Err("当前没有轮到该席位行动");
        }
        let payload = action.payload.as_object().ok_or("动作载荷应为对象")?;
        match (self.step, action.action_type.as_str()) {
            (Step::Roll, "roll") if payload.is_empty() => Ok(Command::Roll),
            (Step::Move, "fly") if payload.len() == 1 => {
                let n = payload
                    .get("plane")
                    .and_then(Value::as_u64)
                    .ok_or("请选择飞机编号 1 至 4")?;
                self.eligible()
                    .find(|&i| n == (i + 1) as u64)
                    .map(Command::Fly)
                    .ok_or("这架飞机当前不能出动")
            }
            _ => Err("请按本阶段的可用动作提交掷骰或选机"),
        }
    }

    /// 生成不消耗随机数的合法兜底动作。
    pub fn fallback(&self, actor: &str) -> Option<GameAction> {
        if self.actor() != Some(actor) {
            return None;
        }
        let (kind, payload) = match self.step {
            Step::Roll => ("roll", json!({})),
            // 优先送最接近终点的飞机归航，相同进度按机号选第一架。
            Step::Move => {
                let i = self
                    .eligible()
                    .max_by_key(|&i| (self.current().planes[i], core::cmp::Reverse(i)))?;
                ("fly", json!({"plane":i+1}))
            }
            Step::Over => return None,
        };
        Some(GameAction {
            action_type: kind.into(),
            payload,
            expected_phase_seq: None,
            client_req_id: None,
        })
    }

    /// 执行经过校验的动作，只有掷骰消耗宿主随机流。
    pub fn execute(&mut self, command: Command, rng: &mut impl PluginRng) -> Vec<NewEvent> {
        match command {
            Command::Roll => self.roll(rng.gen_range_usize(1..7) as u8),
            Command::Fly(index) => self.fly(index),
        }
    }

    fn roll(&mut self, die: u8) -> Vec<NewEvent> {
        self.die = Some(die);
        self.step = Step::Move;
        let actor = self.current().seat.actor_id.clone();
        self.summary = format!("{}掷出 {die} 点", self.current().seat.display_name);
        if self.eligible().next().is_none() {
            self.summary.push_str("，没有可出动的飞机，本次轮空。");
            self.next_turn();
        } else {
            self.summary.push_str("，请选择一架飞机。");
        }
        vec![event(
            "die_rolled",
            Some(&actor),
            json!({"die":die, "summary":self.summary}),
        )]
    }

    /// 在副本上执行同一条航线，计入跨线飞越与叠机，不消耗随机数。
    pub(super) fn projected_returns(&self, index: usize) -> usize {
        self.clone().fly(index).iter().filter(|e| e.event_type == "plane_returned").count()
    }

    fn fly(&mut self, index: usize) -> Vec<NewEvent> {
        // 仅在掷骰已成功且有合法选项时才进入选机阶段。
        let die = self.die.expect("选机阶段应有骰面");
        let actor = self.current().seat.actor_id.clone();
        let color = self.current().color;
        let label = self.current().plane_name(index);
        let mut events = Vec::new();
        let mut returns = 0;
        let mut maneuvers = Vec::new();
        for leg in route(self.current().planes[index], die) {
            let from = color.cell(index, self.current().planes[index]);
            let to = color.cell(index, leg.to);
            let via: Vec<_> = leg
                .via
                .iter()
                .map(|&p| color.cell(index, p).key())
                .collect();
            self.fleets[self.active].planes[index] = leg.to;
            events.push(event(
                "plane_moved",
                Some(&actor),
                json!({
                    "plane_id":self.current().plane_id(index), "color":color.key(), "label":label,
                    "from":from.key(), "to":to.key(), "via":via, "title":leg.kind.title(),
                    "summary":format!("{}{}至{}", label, leg.kind.title(), to.label())
                }),
            ));
            maneuvers.push(leg.kind.title());
            if leg.kind == Maneuver::Express {
                returns += self.capture(Cell::Home(color.opposite(), 3), &actor, &mut events);
            }
            if matches!(to, Cell::Ring(_)) {
                returns += self.capture(to, &actor, &mut events);
            }
        }
        let to = color.cell(index, self.current().planes[index]);
        self.summary = format!("{}{}，抵达{}。", label, maneuvers.join("、"), to.label());
        if returns != 0 {
            self.summary.push_str(&format!("撞回 {returns} 架飞机。"));
        }
        if self.current().arrived() == 4 {
            self.step = Step::Over;
            // 宿主会根据 victory() 追加唯一的 game_finished 事件。
            self.summary = format!(
                "{}的四架飞机全部抵达终点，{}方获胜！",
                self.current().seat.display_name,
                color.name()
            );
        } else if die == 6 {
            self.step = Step::Roll;
            self.summary.push_str("掷出 6 点，再掷一次。");
        } else {
            self.next_turn();
        }
        events
    }

    fn capture(&mut self, cell: Cell, attacker: &str, events: &mut Vec<NewEvent>) -> usize {
        let mut count = 0;
        for (seat, fleet) in self.fleets.iter_mut().enumerate() {
            if seat == self.active {
                continue;
            }
            for index in 0..fleet.planes.len() {
                if fleet.color.cell(index, fleet.planes[index]) == cell {
                    fleet.planes[index] = HANGAR;
                    let label = fleet.plane_name(index);
                    events.push(event(
                        "plane_returned",
                        Some(attacker),
                        json!({
                            "plane_id": fleet.plane_id(index),
                            "owner_id": fleet.seat.actor_id,
                            "color": fleet.color.key(),
                            "label": label,
                            "from": cell.key(),
                            "to": fleet.color.cell(index, HANGAR).key(),
                            "title": "撞回机库",
                            "summary": format!("{label}被撞回机库"),
                        }),
                    ));
                    count += 1;
                }
            }
        }
        count
    }

    fn next_turn(&mut self) {
        self.active = (self.active + 1) % self.fleets.len();
        if self.active == 0 {
            self.round += 1;
        }
        self.step = Step::Roll;
    }

    /// 第四架飞机恰好抵达时结算唯一获胜席。
    pub fn victory(&self) -> Option<VictoryResult> {
        (self.step == Step::Over).then(|| VictoryResult {
            winner_ids: vec![self.current().seat.actor_id.clone()],
            winning_teams: vec![],
            reason: "all_planes_home".into(),
            summary: self.summary.clone(),
        })
    }
}
