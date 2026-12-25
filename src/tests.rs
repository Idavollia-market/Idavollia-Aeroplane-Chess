//! 飞行棋规则回归。覆盖用户选定的骰面、原盘捷径、碰撞、席位权限与整局确定性。

use super::*;
use crate::route::{Cell, Color, FINISH, HANGAR, Maneuver, route};
use crate::state::Step;

/// 对 6 取模前避开均匀采样的拒绝区，从而精确复现指定骰面。
struct Fixed(u8);
impl PluginRng for Fixed {
    fn next_u64(&mut self) -> u64 {
        u64::from(self.0) + 5
    }
}

struct Seeded(u64);
impl PluginRng for Seeded {
    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn input(n: usize) -> InitGameInput {
    let players = (1..=n)
        .rev()
        .map(|i| RoomPlayer {
            id: format!("p{i}"),
            seat_no: i as u32,
            display_name: format!("玩家{i}"),
            player_type: PlayerType::LocalHuman,
        })
        .collect();
    InitGameInput {
        room_id: "test".into(),
        players,
        config: json!({}),
        rng_seed: 123,
    }
}

fn init(n: usize) -> PluginState {
    AeroplaneChess
        .init_game(input(n), &mut Fixed(1))
        .unwrap()
        .state
}

fn action(kind: &str, payload: Value) -> GameAction {
    GameAction {
        action_type: kind.into(),
        payload,
        client_req_id: None,
        expected_phase_seq: None,
    }
}

fn apply(board: &mut Board, kind: &str, payload: Value, die: u8) -> Vec<NewEvent> {
    let a = action(kind, payload);
    let c = board.parse(board.actor().unwrap(), &a).unwrap();
    board.execute(c, &mut Fixed(die))
}

fn fly(board: &mut Board, n: usize, die: u8) -> Vec<NewEvent> {
    apply(board, "roll", json!({}), die);
    apply(board, "fly", json!({"plane":n}), die)
}

fn viewer(access: ViewerAccess, id: &str) -> ViewerContext {
    ViewerContext {
        viewer_id: id.into(),
        role_id: None,
        team_id: None,
        access,
    }
}

fn collect_panel_ids<'a>(node: &'a LayoutNode, out: &mut Vec<&'a str>) {
    match node {
        LayoutNode::Row { children, .. } | LayoutNode::Column { children, .. } => {
            assert!(!children.is_empty(), "布局容器不得为空");
            for child in children {
                collect_panel_ids(child, out);
            }
        }
        LayoutNode::Item { content, .. } => {
            if let StageComponent::NamedSandboxPanel { panel_id } = content {
                out.push(panel_id.as_str());
            }
        }
    }
}

fn board_panels(view: &ProjectedView) -> Vec<&str> {
    assert_eq!(view.ui_directives.len(), 1);
    let UiDirective::Layout { root } = &view.ui_directives[0] else {
        panic!("顶层舞台指令应为 layout");
    };
    let mut ids = Vec::new();
    collect_panel_ids(root, &mut ids);
    assert_eq!(ids.first().copied(), Some("board"));
    ids[1..].to_vec()
}

#[test]
fn setup_filters_gm_orders_seats_and_places_two_opponents_across_the_board() {
    let mut game = input(2);
    game.players.push(RoomPlayer {
        id: "gm".into(),
        display_name: "".into(),
        seat_no: 0,
        player_type: PlayerType::Gm,
    });
    let out = AeroplaneChess.init_game(game, &mut Fixed(1)).unwrap();
    assert_eq!(out.state.identities.len(), 2);
    let b = decode(out.state.data).unwrap();
    assert_eq!(
        b.fleets.iter().map(|f| f.color).collect::<Vec<_>>(),
        [Color::Yellow, Color::Red]
    );
    assert_eq!(b.actor(), Some("p1"));
    for n in [1, 5] {
        assert!(AeroplaneChess.init_game(input(n), &mut Fixed(1)).is_err());
    }
    for fault in 0..5 {
        let mut i = input(2);
        match fault {
            0 => i.players[0].seat_no = 1,
            1 => i.players[0].id = "p1".into(),
            2 => i.players[0].display_name = " ".into(),
            3 => i.players[0].player_type = PlayerType::Npc,
            _ => i.players[0].seat_no = 0,
        }
        assert!(AeroplaneChess.init_game(i, &mut Fixed(1)).is_err());
    }
}

#[test]
fn four_passes_five_launches_and_passes_six_launches_and_rolls_again() {
    for d in 1..=6 {
        let mut b = decode(init(2).data).unwrap();
        apply(&mut b, "roll", json!({}), d);
        if d <= 4 {
            assert_eq!((b.step, b.actor()), (Step::Roll, Some("p2")));
            assert_eq!(b.fleets[0].planes, [HANGAR; 4]);
        } else {
            assert_eq!(b.eligible().count(), 4);
            apply(&mut b, "fly", json!({"plane":3}), d);
            assert_eq!(b.fleets[0].planes, [-1, -1, 0, -1]);
            assert_eq!(b.actor(), Some(if d == 6 { "p1" } else { "p2" }));
            assert_eq!(b.step, Step::Roll);
        }
    }
}

#[test]
fn consecutive_sixes_can_each_move_an_airborne_plane_without_penalty() {
    let mut b = decode(init(2).data).unwrap();
    for _ in 0..3 {
        fly(&mut b, 1, 6);
        assert_eq!(b.actor(), Some("p1"));
    }
    assert_eq!(b.current().planes, [16, -1, -1, -1]);
    fly(&mut b, 1, 5);
    assert_eq!(b.fleets[0].planes, [21, -1, -1, -1]);
    assert_eq!(b.actor(), Some("p2"));
}

#[test]
fn roll_with_no_flyable_plane_reenters_the_phase_for_the_next_seat() {
    let a = ApplyActionInput {
        state: init(2),
        actor_id: "p1".into(),
        action: action("roll", json!({})),
    };
    let o = AeroplaneChess.apply_action(a, &mut Fixed(4)).unwrap();
    assert!(o.reenter_phase);
    assert_eq!(o.state.phase.round_num, 1);
    let a = ApplyActionInput {
        state: o.state,
        actor_id: "p2".into(),
        action: action("roll", json!({})),
    };
    let o = AeroplaneChess.apply_action(a, &mut Fixed(4)).unwrap();
    assert_eq!(o.state.phase.round_num, 2);
}

#[test]
fn routes_match_the_printed_jump_arrow_and_home_gate_for_every_color() {
    let stops = |from, die| route(from, die).iter().map(|l| l.to).collect::<Vec<_>>();
    assert_eq!(stops(9, 5), [14, 18, 30]);
    assert_eq!(stops(15, 3), [18, 30, 34]);
    assert_eq!(stops(45, 1), [46, 50]);
    assert_eq!(stops(45, 5), [50]);
    assert_eq!(stops(50, 1), [51]);
    for (quarter, color) in Color::CLOCKWISE.into_iter().enumerate() {
        let expected = |offset| (quarter as u8 * 13 + offset) % 52;
        assert_eq!(color.cell(0, 18), Cell::Ring(expected(17)));
        assert_eq!(color.cell(0, 30), Cell::Ring(expected(29)));
        assert_eq!(color.cell(0, 50), Cell::Ring(expected(49)));
        assert_eq!(color.cell(0, 51), Cell::Home(color, 1));
    }
    let r = route(54, 5);
    assert_eq!(r[0].via, [55, 56, 55, 54]);
    assert_eq!((r[0].kind, r[0].to), (Maneuver::Advance, 53));
}

#[test]
fn express_returns_enemies_on_landings_and_crossing_but_spares_passed_and_friendly_planes() {
    let mut b = decode(init(4).data).unwrap();
    b.fleets[0].planes = [15, 30, -1, -1];
    b.fleets[1].planes = [5, 17, 17, 4]; // 黄方相对 18、30、30、17 格。
    b.fleets[2].planes = [53, 53, 52, 54];
    apply(&mut b, "roll", json!({}), 3);
    assert_eq!(b.public_state()["fleets"][0]["planes"][0]["destination"]["returns"], 5);
    let events = apply(&mut b, "fly", json!({"plane":1}), 3);
    assert_eq!(b.fleets[0].planes, [34, 30, -1, -1]);
    assert_eq!(b.fleets[1].planes, [-1, -1, -1, 4]);
    assert_eq!(b.fleets[2].planes, [-1, -1, 52, 54]);
    assert_eq!(
        events
            .iter()
            .filter(|e| e.event_type == "plane_returned")
            .count(),
        5
    );
}

#[test]
fn a_stack_moves_one_plane_only_and_opposing_stacks_do_not_block_passage() {
    let mut b = decode(init(2).data).unwrap();
    b.fleets[0].planes = [30, 30, FINISH, -1];
    b.fleets[1].planes = [5, 5, -1, -1]; // 黄方相对 31 格。
    fly(&mut b, 2, 3);
    assert_eq!(b.fleets[0].planes, [30, 33, FINISH, -1]);
    assert_eq!(b.fleets[1].planes, [5, 5, -1, -1]);
}

#[test]
fn finishing_requires_an_exact_landing_and_victory_supersedes_a_bonus_roll() {
    let mut b = decode(init(2).data).unwrap();
    b.fleets[0].planes = [FINISH, FINISH, FINISH, 55];
    fly(&mut b, 4, 6);
    assert_eq!(b.current().planes[3], 51);
    assert!(b.victory().is_none());
    b.fleets[0].planes[3] = 50;
    let final_events = fly(&mut b, 4, 6);
    assert_eq!(final_events.len(), 1);
    assert_eq!(final_events[0].event_type, "plane_moved");
    assert_eq!(b.victory().unwrap().winner_ids, ["p1"]);
    assert_eq!(b.actor(), None);
    assert!(b.offers(&viewer(ViewerAccess::Player, "p1")).is_empty());
    assert!(b.fallback("p1").is_none());
}

#[test]
fn validation_rejects_wrong_actor_phase_plane_and_forged_dice() {
    let mut b = decode(init(2).data).unwrap();
    assert!(b.parse("p2", &action("roll", json!({}))).is_err());
    assert!(b.parse("p1", &action("roll", json!({"die":6}))).is_err());
    assert!(b.parse("p1", &action("fly", json!({"plane":1}))).is_err());
    b.fleets[0].planes = [1, FINISH, -1, -1];
    apply(&mut b, "roll", json!({}), 2);
    assert_eq!(b.eligible().collect::<Vec<_>>(), [0]);
    for p in [
        json!({}),
        json!({"plane":2}),
        json!({"plane":3}),
        json!({"plane":0}),
        json!({"plane":"1"}),
        json!({"plane":17}),
        json!({"plane":1,"to":56}),
    ] {
        assert!(b.parse("p1", &action("fly", p)).is_err());
    }
    assert!(b.parse("p1", &action("roll", json!({}))).is_err());
}

#[test]
fn selection_offers_exactly_the_authorized_planes_and_spectators_are_read_only() {
    let mut b = decode(init(2).data).unwrap();
    apply(&mut b, "roll", json!({}), 5);
    let mine = b.project(viewer(ViewerAccess::Player, "p1"));
    assert!(mine.public_state.get("winner").is_none());
    assert!(mine.public_state["fleets"][1]["planes"][0].get("destination").is_none());
    assert_eq!(
        mine.public_state["fleets"][0]["planes"][0]["destination"],
        json!({"cell":"yellow-apron","label":"黄方起飞坪","stops":["yellow-apron"],"legs":[{"maneuver":"起飞","location":"黄方起飞坪"}]})
    );
    assert_eq!(
        mine.allowed_actions[0].payload_schema["properties"]["plane"]["enum"],
        json!([1, 2, 3, 4])
    );
    assert_eq!(board_panels(&mine), vec!["flight_plan"]);
    for (access, id) in [
        (ViewerAccess::Player, "p2"),
        (ViewerAccess::Player, "outsider"),
        (ViewerAccess::Spectator, "p1"),
        (ViewerAccess::AuthorizedReplay, "p1"),
        (ViewerAccess::AuthorizedSpectator, "p1"),
    ] {
        let v = b.project(viewer(access, id));
        assert!(v.allowed_actions.is_empty());
        assert_eq!(board_panels(&v), vec!["flight_plan"]);
        assert_eq!(v.private_state, json!({}));
        assert_eq!(v.public_state, mine.public_state);
    }
}

#[test]
fn public_board_groups_positions_and_limits_choices_to_flyable_planes() {
    let mut b = decode(init(2).data).unwrap();
    b.fleets[0].planes = [0, 0, 55, FINISH];
    apply(&mut b, "roll", json!({}), 1);
    let view = b.project(viewer(ViewerAccess::Player, "p1"));
    let planes = &view.public_state["fleets"][0]["planes"];
    assert_eq!(planes[0]["cell"], "yellow-apron");
    assert_eq!(planes[1]["cell"], planes[0]["cell"]);
    assert_eq!(planes[2]["cell"], "yellow-home-5");
    assert_eq!(planes[3]["cell"], "yellow-home-6");
    assert_eq!(view.public_state["fleets"][1]["planes"][0]["cell"], "red-hangar-1");
    assert_eq!(
        view.allowed_actions[0].payload_schema["properties"]["plane"]["enum"],
        json!([1, 2, 3])
    );
    assert_eq!(planes[2]["destination"]["cell"], "yellow-home-6");
}

#[test]
fn plan_mounts_only_for_selection_and_shows_the_route_used_by_the_rules() {
    let mut b = decode(init(2).data).unwrap();
    b.fleets[0].planes[0] = 9;
    let project = |b: &Board| b.project(viewer(ViewerAccess::Player, "p1"));
    assert!(board_panels(&project(&b)).is_empty());
    assert_eq!(project(&b).allowed_actions[0].action_type, "roll");
    apply(&mut b, "roll", json!({}), 5);
    let view = project(&b);
    let destination = &view.public_state["fleets"][0]["planes"][0]["destination"];
    let color = b.current().color;
    let expected = [(14, "前进"), (18, "同色跳格"), (30, "跨线飞越")]
        .map(|(to, kind)| json!({"maneuver":kind, "location":color.cell(0, to).label()}));
    assert_eq!(destination["legs"], json!(expected));
    apply(&mut b, "fly", json!({"plane":1}), 5);
    let after = project(&b);
    assert!(board_panels(&after).is_empty());
    assert_eq!(
        destination["cell"],
        after.public_state["fleets"][0]["planes"][0]["cell"]
    );
}

#[test]
fn layout_tree_uses_responsive_row_in_move_and_single_board_in_roll_and_over() {
    let mut b = decode(init(2).data).unwrap();
    let roll_view = b.project(viewer(ViewerAccess::Player, "p1"));
    let roll_wire = serde_json::to_value(&roll_view.ui_directives).unwrap();
    assert_eq!(
        roll_wire,
        json!([{
            "component": "layout",
            "root": {
                "kind": "item",
                "height": "auto",
                "content": { "component": "sandbox_panel", "panel_id": "board" }
            }
        }])
    );

    apply(&mut b, "roll", json!({}), 5);
    let move_view = b.project(viewer(ViewerAccess::Spectator, "observer"));
    let move_wire = serde_json::to_value(&move_view.ui_directives).unwrap();
    assert_eq!(move_wire[0]["component"], "layout");
    assert_eq!(move_wire[0]["root"]["kind"], "row");
    assert!(move_wire[0]["root"].get("width").is_none());
    assert_eq!(move_wire[0]["root"]["children"][0]["width"], json!({"fr": 2}));
    assert_eq!(move_wire[0]["root"]["children"][0]["height"], "auto");
    assert_eq!(move_wire[0]["root"]["children"][0]["min_width"], 480);
    assert_eq!(
        move_wire[0]["root"]["children"][0]["content"],
        json!({"component": "sandbox_panel", "panel_id": "board"})
    );
    assert_eq!(move_wire[0]["root"]["children"][1]["width"], json!({"fr": 1}));
    assert_eq!(move_wire[0]["root"]["children"][1]["height"], "auto");
    assert_eq!(move_wire[0]["root"]["children"][1]["min_width"], 260);
    assert_eq!(move_wire[0]["root"]["children"][1]["max_width"], 380);
    assert_eq!(
        move_wire[0]["root"]["children"][1]["content"],
        json!({"component": "sandbox_panel", "panel_id": "flight_plan"})
    );

    b.fleets[0].planes = [FINISH, FINISH, FINISH, 50];
    b.step = Step::Roll;
    fly(&mut b, 4, 6);
    assert_eq!(b.step, Step::Over);
    let over_view = b.project(viewer(ViewerAccess::AuthorizedReplay, "p1"));
    assert!(over_view.allowed_actions.is_empty());
    assert!(board_panels(&over_view).is_empty());
    let over_wire = serde_json::to_value(&over_view.ui_directives).unwrap();
    assert_eq!(over_wire[0]["root"]["kind"], "item");
}

#[test]
fn all_viewers_receive_the_same_public_flight_path_at_the_committed_step() {
    let mut b = decode(init(2).data).unwrap();
    let events = fly(&mut b, 2, 5)
        .into_iter()
        .enumerate()
        .map(|(i, e)| GameEvent {
            seq: i as u64 + 9,
            created_at_ms: 0,
            event_type: e.event_type,
            actor_id: e.actor_id,
            payload: e.payload,
            visibility: e.visibility,
        })
        .collect::<Vec<_>>();
    let state = PluginState {
        phase: b.phase(),
        data: encode(&b).unwrap(),
        identities: Default::default(),
    };
    for v in [
        viewer(ViewerAccess::Player, "p1"),
        viewer(ViewerAccess::Player, "p2"),
        viewer(ViewerAccess::Spectator, "observer"),
    ] {
        let p = AeroplaneChess
            .project_presentation(ProjectPresentationInput {
                state: state.clone(),
                viewer: v,
                step_events: events.clone(),
            })
            .unwrap()
            .unwrap();
        assert_eq!(p.cues.len(), 1);
        assert_eq!(p.cues[0].from, Some(BoardAnchor::custom("yellow-hangar-2")));
        assert_eq!(p.cues[0].to, Some(BoardAnchor::custom("yellow-apron")));
        assert_eq!(
            p.cues[0].subject,
            Some(MotionSubject::instance(
                "yellow-2",
                Some("yellow".into()),
                Some("黄方 2 号机".into())
            ))
        );
    }
    assert!(presentation::project(&[]).is_none());
}

#[test]
fn seeded_fallback_games_finish_reproducibly_at_all_supported_player_counts() {
    for count in 2..=4 {
        let run = || {
            let mut b = decode(init(count).data).unwrap();
            let mut rng = Seeded(2026);
            let mut transcript = Vec::new();
            for _ in 0..3000 {
                if b.victory().is_some() {
                    return (b.victory(), transcript);
                }
                let actor = b.actor().unwrap();
                let action = b.fallback(actor).unwrap();
                let command = b.parse(actor, &action).unwrap();
                transcript.extend(b.execute(command, &mut rng));
            }
            panic!("兜底对局应在动作上限内结束")
        };
        let a = run();
        assert!(a.0.is_some());
        assert_eq!(a, run());
    }
}
