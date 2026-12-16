//! 飞行路线。把每架飞机相对本色起飞坪的步数换算成公共格、终点航道与分段落点。

use alloc::{format, string::String, vec, vec::Vec};
use serde::{Deserialize, Serialize};

/// 机库中的飞机尚未进入路线。
pub(super) const HANGAR: i8 = -1;
/// 起飞坪是已起飞飞机的计步原点。
pub(super) const APRON: i8 = 0;
/// 从本色起飞坪计数的最后一个公共格，下一步转入专属航道。
pub(super) const GATE: i8 = 50;
/// 每色终点航道第六格的箭头。
pub(super) const FINISH: i8 = 56;

/// 原图四色的顺时针顺序，每色起飞坪在公共航线上相隔十三格。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Color {
    Yellow,
    Green,
    Red,
    Blue,
}

impl Color {
    pub(super) const CLOCKWISE: [Self; 4] = [Self::Yellow, Self::Green, Self::Red, Self::Blue];

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Red => "red",
            Self::Blue => "blue",
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Yellow => "黄",
            Self::Green => "绿",
            Self::Red => "红",
            Self::Blue => "蓝",
        }
    }

    pub(super) fn opposite(self) -> Self {
        Self::CLOCKWISE[(self as usize + 2) % 4]
    }

    /// 同一点数进度在不同颜色中映射到不同的印刷棋位。
    pub(super) fn cell(self, plane: usize, progress: i8) -> Cell {
        match progress {
            HANGAR => Cell::Hangar(self, plane),
            APRON => Cell::Apron(self),
            1..=GATE => Cell::Ring((13 * self as u8 + progress as u8 - 1) % 52),
            _ => Cell::Home(self, (progress - GATE) as u8),
        }
    }
}

/// 仅公共航线使用全桌共享编号，机库、起飞坪与终点航道分别归属各色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cell {
    Hangar(Color, usize),
    Apron(Color),
    Ring(u8),
    Home(Color, u8),
}

impl Cell {
    pub(super) fn key(self) -> String {
        match self {
            Self::Hangar(c, p) => format!("{}-hangar-{}", c.key(), p + 1),
            Self::Apron(c) => format!("{}-apron", c.key()),
            Self::Ring(n) => format!("ring-{n}"),
            Self::Home(c, n) => format!("{}-home-{n}", c.key()),
        }
    }

    pub(super) fn label(self) -> String {
        match self {
            Self::Hangar(c, _) => format!("{}方机库", c.name()),
            Self::Apron(c) => format!("{}方起飞坪", c.name()),
            Self::Ring(n) => format!("公共航线 {} 格", n + 1),
            Self::Home(c, 6) => format!("{}方终点", c.name()),
            Self::Home(c, n) => format!("{}方航道第 {n} 格", c.name()),
        }
    }
}

/// 一次选机可依次触发移动、跳格与虚线飞越。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Maneuver {
    Launch,
    Advance,
    Jump,
    Express,
}

impl Maneuver {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Launch => "起飞",
            Self::Advance => "前进",
            Self::Jump => "同色跳格",
            Self::Express => "跨线飞越",
        }
    }
}

/// 分段落点供撞机结算，途经点用于逐格移动与终点折返演出。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Leg {
    pub(super) kind: Maneuver,
    pub(super) via: Vec<i8>,
    pub(super) to: i8,
}

/// 机库只接受五、六点，归航飞机永久退出选择。
pub(super) fn movable(from: i8, die: u8) -> bool {
    from < FINISH && (from != HANGAR || die >= 5)
}

/// 返回一架合法飞机在此次骰面下完整的印刷航线。
pub(super) fn route(from: i8, die: u8) -> Vec<Leg> {
    if from == HANGAR {
        return vec![Leg {
            kind: Maneuver::Launch,
            via: vec![],
            to: APRON,
        }];
    }
    let reflect = |step: i8| {
        if step > FINISH {
            2 * FINISH - step
        } else {
            step
        }
    };
    let landing = reflect(from + die as i8);
    let mut legs = vec![Leg {
        kind: Maneuver::Advance,
        via: (1..die).map(|i| reflect(from + i as i8)).collect(),
        to: landing,
    }];
    // 正踩虚线起点时先飞后跳；从前一个同色格跳到起点时先跳后飞。
    // 终点航道入口也是本色格，此处必须拐入航道。
    if landing < GATE && landing % 4 == 2 {
        let jump = |to| Leg {
            kind: Maneuver::Jump,
            via: vec![],
            to,
        };
        let express = || Leg {
            kind: Maneuver::Express,
            via: vec![],
            to: 30,
        };
        match landing {
            14 => legs.extend([jump(18), express()]),
            18 => legs.extend([express(), jump(34)]),
            _ => legs.push(jump(landing + 4)),
        }
    }
    legs
}
