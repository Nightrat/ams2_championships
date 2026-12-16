use super::*;
use crate::game::recorder::ams2::{GAME_STATE_IN_GAME, RACE_STATE_RACING, SESSION_RACE};
use crate::game::shared_memory::disconnected;
use crate::game::spotter::TitleBrief;

// ── helpers ───────────────────────────────────────────────────────────────────

/// A car racing at `pos`, `gap` seconds behind the car ahead on the same lap. "Me" is the player.
fn car(name: &str, pos: u32, gap: f32) -> ParticipantData {
    ParticipantData {
        name: name.into(),
        car_name: String::new(),
        car_class: String::new(),
        is_active: true,
        is_player: name == "Me",
        race_position: pos,
        laps_completed: 5,
        current_lap: 6,
        current_lap_distance: 0.0,
        cur_s1: -1.0,
        cur_s2: -1.0,
        cur_s3: -1.0,
        best_s1: -1.0,
        best_s2: -1.0,
        best_s3: -1.0,
        fastest_lap_time: 0.0,
        last_lap_time: 0.0,
        world_pos_x: 0.0,
        world_pos_z: 0.0,
        interval_gap_secs: if pos == 1 { -1.0 } else { gap },
        interval_gap_laps: 0,
        in_pits: false,
        race_state: RACE_STATE_RACING,
    }
}

fn race(cars: Vec<ParticipantData>) -> LiveSessionData {
    let mut d = disconnected();
    d.connected = true;
    d.game_state = GAME_STATE_IN_GAME;
    d.session_state = SESSION_RACE;
    d.track_location = "Track".into();
    d.laps_in_event = 20;
    d.num_participants = cars.len() as i32;
    d.participants = cars;
    d
}

/// Points to sixth, the target sixth, a teammate and a rival.
fn brief() -> RaceBrief {
    RaceBrief {
        target: Some("finish 6th or better".into()),
        target_place: Some(6),
        teammates: vec!["Mate".into()],
        rival: Some("Rival".into()),
        points_system: vec![9, 6, 4, 3, 2, 1],
        ..Default::default()
    }
}

fn now<'a>(data: &'a LiveSessionData, brief: Option<&'a RaceBrief>, laps_to_go: Option<u32>) -> Now<'a> {
    Now {
        brief,
        data,
        player: data.participants.iter().find(|p| p.is_player).expect("a player"),
        at: Instant::now(),
        laps_to_go,
        radio: Vec::new(),
        car: None,
    }
}

fn facts_of(ask: &EngineerAsk) -> Value {
    serde_json::from_str(&ask.prompt).expect("the prompt is JSON")
}

fn lap(lap: u32, wear: f32, ahead: Option<(&str, f32)>, behind: Option<(&str, f32)>) -> LapRecord {
    let n = |s: Option<(&str, f32)>| s.map(|(name, gap)| Neighbour { name: name.into(), gap });
    LapRecord { lap, wear, ahead: n(ahead), behind: n(behind) }
}

/// The player at `pos` in a field of ten, the rest in order around them.
fn field_with_me_at(pos: u32) -> LiveSessionData {
    let cars = (1..=10)
        .map(|p| if p == pos { car("Me", p, 2.0) } else { car(&format!("Car {p}"), p, 2.0) })
        .collect();
    race(cars)
}

// ── strategy ──────────────────────────────────────────────────────────────────

#[test]
fn test_tyres_that_will_not_last_come_first() {
    let data = field_with_me_at(3);
    let b = brief();
    // 5 % a lap from 65 %, six to go: 95 % at the flag.
    let laps: VecDeque<_> = [0.50, 0.55, 0.60, 0.65].iter().enumerate().map(|(i, w)| lap(i as u32, *w, None, None)).collect();
    let (s, why) = stance(&now(&data, Some(&b), Some(6)), &laps).unwrap();
    assert_eq!(s, Stance::ManageTyres);
    assert_eq!(why["tyres"]["at_the_flag_percent"], "95");
    assert_eq!(why["tyres"]["will_last"], false);
    // With two to go they last as far as it matters.
    let (s, _) = stance(&now(&data, Some(&b), Some(2)), &laps).unwrap();
    assert_ne!(s, Stance::ManageTyres);
}

#[test]
fn test_a_car_ahead_caught_in_time_for_points_is_an_attack() {
    // Seventh, no points; sixth pays one and is the target. Half a second a lap on a 1.5 s gap.
    let data = field_with_me_at(7);
    let b = brief();
    let laps: VecDeque<_> = [3.0, 2.5, 2.0, 1.5]
        .iter()
        .enumerate()
        .map(|(i, g)| lap(i as u32, 0.1, Some(("Car 6", *g)), None))
        .collect();
    let (s, why) = stance(&now(&data, Some(&b), Some(10)), &laps).unwrap();
    assert_eq!(s, Stance::Attack);
    assert_eq!(why["car_ahead"]["you_gain_per_lap"], "0.50");
    assert_eq!(why["car_ahead"]["caught_before_the_flag"], true);
    assert_eq!(why["points_for_one_place_more"], 1);
    // Out of time: two laps cannot close 1.5 s at half a second.
    assert!(stance(&now(&data, Some(&b), Some(2)), &laps).is_none());
}

#[test]
fn test_a_car_behind_catching_a_place_worth_points_is_defended_before_anything_is_attacked() {
    let data = field_with_me_at(6);
    let b = brief();
    let laps: VecDeque<_> = [3.0, 2.4, 1.8, 1.2]
        .iter()
        .enumerate()
        .map(|(i, g)| lap(i as u32, 0.1, Some(("Car 5", 4.0 - i as f32 * 0.6)), Some(("Car 7", *g))))
        .collect();
    let (s, why) = stance(&now(&data, Some(&b), Some(10)), &laps).unwrap();
    assert_eq!(s, Stance::Defend);
    assert_eq!(why["car_behind"]["it_gains_per_lap"], "0.60");
    assert_eq!(why["target"]["met_as_it_stands"], true);
}

#[test]
fn test_points_safe_and_nothing_in_reach_is_bring_it_home_and_nothing_at_stake_is_silence() {
    let b = brief();
    let quiet = |pos: u32| -> VecDeque<LapRecord> {
        (0..4).map(|i| lap(i, 0.1, Some((&*format!("Car {}", pos - 1), 8.0)), Some((&*format!("Car {}", pos + 1), 8.0)))).collect()
    };
    let data = field_with_me_at(3);
    assert_eq!(stance(&now(&data, Some(&b), Some(10)), &quiet(3)).unwrap().0, Stance::BringItHome);
    // Ninth: no points, outside the target, nothing to win or lose.
    let data = field_with_me_at(9);
    assert!(stance(&now(&data, Some(&b), Some(10)), &quiet(9)).is_none());
}

#[test]
fn test_the_title_fight_decides_how_much_risk_is_worth_taking() {
    let data = field_with_me_at(3);
    let with_title = |player_points: i32, rival_points: i32| RaceBrief {
        title: Some(TitleBrief {
            player_points,
            rivals: vec![("Car 1".into(), rival_points)],
            races_left_after: 0,
            points_system: vec![9, 6, 4, 3, 2, 1],
        }),
        ..brief()
    };
    let calm: VecDeque<_> = (0..4).map(|i| lap(i, 0.1, Some(("Car 2", 8.0)), Some(("Car 4", 8.0)))).collect();
    // As it stands: me 20 + 4 = 24, the leader 10 + 9 = 19 — ahead: bring it home.
    let b = with_title(20, 10);
    let (s, why) = stance(&now(&data, Some(&b), Some(10)), &calm).unwrap();
    assert_eq!(s, Stance::BringItHome);
    assert_eq!(why["title"]["lead_as_it_stands"], 5);
    // As it stands: me 12 + 4 = 16, the leader 10 + 9 = 19 — behind: places are needed.
    let b = with_title(12, 10);
    assert_eq!(stance(&now(&data, Some(&b), Some(10)), &calm).unwrap().0, Stance::MustGain);
    // Ahead by 1, and the car behind catching would take a place worth 1: defend.
    let b = with_title(16, 10);
    let caught: VecDeque<_> = [3.0, 2.4, 1.8, 1.2].iter().enumerate().map(|(i, g)| lap(i as u32, 0.1, None, Some(("Car 4", *g)))).collect();
    assert_eq!(stance(&now(&data, Some(&b), Some(10)), &caught).unwrap().0, Stance::Defend);
}

#[test]
fn test_a_strategy_call_is_made_when_the_stance_changes_and_not_too_often() {
    let b = brief();
    let mut w = RaceWatch::default();
    let at_lap = |w: &mut RaceWatch, laps_completed: u32, pos: u32, gap_ahead: f32| {
        let mut data = field_with_me_at(pos);
        for p in data.participants.iter_mut() {
            p.laps_completed = laps_completed;
            if p.is_player {
                p.interval_gap_secs = gap_ahead;
            }
        }
        data.player_telemetry.tyre_wear = [0.1; 4];
        let n = now(&data, Some(&b), Some(20 - laps_completed));
        w.line(&n, true).map(|a| facts_of(&a)["facts"]["stance"].as_str().unwrap().to_string())
    };
    // Third, nothing close: bring it home — but not before lap 3.
    assert_eq!(at_lap(&mut w, 1, 3, 8.0), None);
    assert_eq!(at_lap(&mut w, 2, 3, 8.0), None);
    assert_eq!(at_lap(&mut w, 3, 3, 8.0).as_deref(), Some("bring_it_home"));
    // The same stance is not called again.
    assert_eq!(at_lap(&mut w, 4, 3, 8.0), None);
    // Now seventh, the car ahead coming back at 1.5 s a lap — but three laps must pass first.
    assert_eq!(at_lap(&mut w, 5, 7, 6.0), None);
    assert_eq!(at_lap(&mut w, 6, 7, 4.5), None, "a lap at seventh is not yet a trend");
    assert_eq!(at_lap(&mut w, 7, 7, 3.0).as_deref(), Some("attack"));
}

#[test]
fn test_a_fresh_set_of_tyres_starts_the_wear_over() {
    let b = brief();
    let mut w = RaceWatch::default();
    let mut data = field_with_me_at(3);
    for wear in [0.6, 0.65, 0.7] {
        data.player_telemetry.tyre_wear = [wear; 4];
        w.line(&now(&data, Some(&b), Some(10)), true);
    }
    data.player_telemetry.tyre_wear = [0.02; 4];
    w.line(&now(&data, Some(&b), Some(10)), true);
    assert_eq!(w.laps.len(), 1);
    assert!(wear_rate(&w.laps).is_none());
}

// ── rival news ────────────────────────────────────────────────────────────────

#[test]
fn test_the_rival_retiring_and_the_teammate_pitting_are_news_once() {
    let b = brief();
    let mut w = RaceWatch::default();
    let frame = |rival_state: u32, mate_pits: bool| {
        let mut mate = car("Mate", 2, 1.0);
        mate.in_pits = mate_pits;
        let mut rival = car("Rival", 3, 1.0);
        rival.race_state = rival_state;
        race(vec![car("Leader", 1, 0.0), mate, rival, car("Me", 4, 1.0)])
    };
    // First read: silent, whatever it finds.
    assert!(w.cars(&now(&frame(RACE_STATE_RACING, true), Some(&b), Some(10))).is_empty());
    assert!(w.cars(&now(&frame(RACE_STATE_RACING, false), Some(&b), Some(10))).is_empty());

    let asks = w.cars(&now(&frame(RACE_STATE_RETIRED, true), Some(&b), Some(10)));
    let what: Vec<(String, String)> = asks
        .iter()
        .map(|a| {
            let f = facts_of(a);
            (f["facts"]["driver"].as_str().unwrap().into(), f["facts"]["what"].as_str().unwrap().into())
        })
        .collect();
    assert_eq!(what, [("Mate".to_string(), "pitted".to_string()), ("Rival".into(), "retired".into())]);
    let retired = facts_of(&asks[1]);
    assert_eq!(retired["event"]["trigger"], "rival_news");
    assert_eq!(retired["facts"]["role"], "rival");
    assert_eq!(retired["facts"]["reason_known"], false);
    // Once.
    assert!(w.cars(&now(&frame(RACE_STATE_RETIRED, true), Some(&b), Some(10))).is_empty());
}

#[test]
fn test_a_place_won_from_the_rival_is_news_with_the_pace_behind_it() {
    let b = brief();
    let mut w = RaceWatch::default();
    let before = race(vec![car("Leader", 1, 0.0), car("Rival", 2, 1.0), car("Me", 3, 0.6)]);
    w.cars(&now(&before, Some(&b), Some(10)));
    let mut after = race(vec![car("Leader", 1, 0.0), car("Me", 2, 1.0), car("Rival", 3, 0.4)]);
    after.participants[1].last_lap_time = 90.1;
    after.participants[2].last_lap_time = 90.5;
    w.cars(&now(&after, Some(&b), Some(10)));
    let asks = w.settled(&now(&after, Some(&b), Some(10)));
    assert_eq!(asks.len(), 1);
    let f = facts_of(&asks[0]);
    assert_eq!(f["facts"]["what"], "passed");
    assert_eq!(f["facts"]["gap"], "0.4");
    assert_eq!(f["facts"]["last_lap"], "you were 0.400 seconds quicker last lap");
    // Held: nothing more.
    assert!(w.settled(&now(&after, Some(&b), Some(10))).is_empty());
}

#[test]
fn test_no_news_without_the_careers_brief() {
    let mut w = RaceWatch::default();
    let data = race(vec![car("Rival", 1, 0.0), car("Me", 2, 1.0)]);
    assert!(w.cars(&now(&data, None, Some(10))).is_empty());
    assert!(w.settled(&now(&data, None, Some(10))).is_empty());
}

// ── fuel and the title run-in ─────────────────────────────────────────────────

#[test]
fn test_fuel_short_gives_the_saving_a_lap() {
    let data = field_with_me_at(4);
    let b = brief();
    // 10 litres, 2.5 a lap, five laps to run: 2.0 a lap will do — save 0.5, a fifth.
    let f = facts_of(&fuel_short(&now(&data, Some(&b), Some(5)), 10.0, 2.5, 5.0).unwrap());
    assert_eq!(f["event"]["trigger"], "fuel_short");
    assert_eq!(f["facts"]["use_per_lap_to_finish_litres"], "2.00");
    assert_eq!(f["facts"]["save_per_lap_litres"], "0.50");
    assert_eq!(f["facts"]["save_per_lap_percent"], "20");
    // Enough fuel: nothing to say.
    assert!(fuel_short(&now(&data, Some(&b), Some(5)), 20.0, 2.5, 5.0).is_none());
}

#[test]
fn test_the_title_run_in_tells_what_the_title_hangs_on() {
    let data = field_with_me_at(3);
    let b = RaceBrief {
        title: Some(TitleBrief {
            player_points: 20,
            rivals: vec![("Car 1".into(), 10)],
            races_left_after: 0,
            points_system: vec![9, 6, 4, 3, 2, 1],
        }),
        ..brief()
    };
    let f = facts_of(&title_run_in(&now(&data, Some(&b), Some(5))).unwrap());
    assert_eq!(f["event"]["trigger"], "title_run_in");
    assert_eq!(f["facts"]["lead_as_it_stands"], 5);
    assert_eq!(f["facts"]["your_points_if_it_ended_now"], 24);
    assert_eq!(f["facts"]["contenders"][0]["points_if_it_ended_now"], 19);
    assert_eq!(f["facts"]["points_lost_by_dropping_one_place"], 1);
    assert_eq!(f["facts"]["decided"], false);
    assert_eq!(f["facts"]["car_behind"]["name"], "Car 4");
    // No title fight: no run-in.
    assert!(title_run_in(&now(&data, Some(&brief()), Some(5))).is_none());
}

#[test]
fn test_the_engineers_own_lines_go_first_in_the_radio() {
    let prompt = r#"{"recent_radio":[{"who":"spotter","said":"Position 4"}]}"#;
    let out: Value =
        serde_json::from_str(&super::super::with_own_lines(prompt, &["Box this lap.".into()])).unwrap();
    assert_eq!(out["recent_radio"][0], json!({ "who": "engineer", "said": "Box this lap." }));
    assert_eq!(out["recent_radio"][1]["said"], "Position 4");
    assert_eq!(super::super::with_own_lines("not json", &["x".into()]), "not json");
    assert_eq!(super::super::with_own_lines(prompt, &[]), prompt);
}
