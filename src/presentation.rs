//! 飞机与骰子的桌面演出。锚点和途经格全部来自宿主已裁剪的本步事件。

use alloc::{format, string::ToString};
use plugin_sdk::{CueBuilder, PresentationBuilder, abi::*};
use serde_json::Value;

/// 普通掷骰与移动使用快播；连跳、撞回和终局使用可跳过的分拍队列。
pub(super) fn project(events: &[GameEvent]) -> Option<Presentation> {
    let batch = events.last()?.seq.to_string();
    let complex = events
        .iter()
        .filter(|e| {
            matches!(
                e.event_type.as_str(),
                "plane_moved" | "plane_returned" | "game_finished"
            )
        })
        .count()
        > 1;
    let mut builder = if complex {
        PresentationBuilder::queue(batch)
    } else {
        PresentationBuilder::new(batch)
    };
    for event in events {
        let p = &event.payload;
        let cue = match event.event_type.as_str() {
            "die_rolled" => {
                let d = p["die"].as_u64()?;
                CueBuilder::new(MotionKind::Roll)
                    .to(BoardAnchor::instance("die"))
                    .result(d.to_string())
                    .card_asset(format!("die_{d}"))
                    .title(format!("{d} 点"))
            }
            "plane_moved" | "plane_returned" => {
                let mut cue = CueBuilder::new(MotionKind::Move)
                    .subject(MotionSubject::instance(
                        p["plane_id"].as_str()?,
                        Some(p["color"].as_str()?.into()),
                        Some(p["label"].as_str()?.into()),
                    ))
                    .from(BoardAnchor::custom(p["from"].as_str()?))
                    .to(BoardAnchor::custom(p["to"].as_str()?))
                    .card_asset(p["color"].as_str()?)
                    .title(p["title"].as_str()?)
                    .detail(p["summary"].as_str()?)
                    .hold_ms(220);
                for cell in p["via"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    cue = cue.via(BoardAnchor::custom(cell));
                }
                cue
            }
            "game_finished" => CueBuilder::new(MotionKind::Phase)
                .title("全部归航")
                .detail(p["summary"].as_str()?),
            _ => continue,
        };
        builder.push(cue);
        // 原图面板播放完整航线；标准牌桌没有航线格，用对应席位上的浮字呈现同一段移动。
        if matches!(event.event_type.as_str(), "plane_moved" | "plane_returned") {
            let owner = p["owner_id"].as_str().or(event.actor_id.as_deref())?;
            builder.push(
                CueBuilder::new(MotionKind::Float)
                    .to(BoardAnchor::seat(owner))
                    .result(format!("{}{}", p["label"].as_str()?, p["title"].as_str()?))
                    .hold_ms(0),
            );
        }
        builder.next_group();
    }
    builder.build()
}
