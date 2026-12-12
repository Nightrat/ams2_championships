use super::*;
use crate::game::server_api::{EnumValue, Track, Vehicle, VehicleClass};
use std::fs;

fn tmp_dir(tag: &str) -> PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_server_setups_{tag}_{ns}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn values(pairs: &[(&str, i64)]) -> Vec<EnumValue> {
    pairs
        .iter()
        .map(|(name, value)| EnumValue {
            value: *value,
            name: name.to_string(),
        })
        .collect()
}

/// A server's lists, small enough to read: every flag a power of two, so a sum names its flags.
fn lists() -> ServerLists {
    let mut enums = std::collections::BTreeMap::new();
    for (name, list) in [
        ("damage", values(&[("OFF", 0), ("VISUAL_ONLY", 1), ("PERFORMANCEIMPACTING", 2), ("FULL", 3)])),
        ("tire_wear", values(&[("OFF", 0), ("SLOW", 2), ("STANDARD", 3)])),
        ("fuel_usage", values(&[("OFF", 0), ("STANDARD", 1)])),
        ("penalties", values(&[("NONE", 0), ("FULL", 1)])),
        ("allowed_view", values(&[("Any", 0), ("CockpitHelmet", 1)])),
        ("weather", values(&[("Clear", 100), ("LightRain", 200), ("Storm", 300)])),
        ("damage_scale", values(&[("LOW", 0), ("MEDIUM", 1), ("HIGH", 2)])),
        ("random_failures", values(&[("OFF", 0), ("STANDARD", 1)])),
        ("pit_control", values(&[("Auto", 0), ("Manual", 1)])),
        ("livetrack_preset", values(&[("Default Progressing", 0), ("Wet", 1), ("Heavy Rubber", 6)])),
        ("privatesession", values(&[("Off", 0), ("Solo", 1)])),
        ("scheduledfcy", values(&[("Off", 0), ("50%", 2)])),
        ("online_rep", values(&[("U", 0), ("B", 6)])),
        ("grid_positions", values(&[("Default", 0), ("PlayerLast", 3)])),
    ] {
        enums.insert(name.to_string(), list);
    }
    ServerLists {
        tracks: vec![
            Track { id: 101, name: "Interlagos GP".into(), grid_size: 26 },
            Track { id: 102, name: "Kart Park".into(), grid_size: 12 },
        ],
        classes: vec![VehicleClass { id: 7, name: "GT3".into(), label: "GT3 2020".into() }],
        vehicles: vec![Vehicle { id: 900, name: "Car A".into(), class: "GT3".into() }],
        enums,
        flags: values(&[
            ("ALLOW_CUSTOM_VEHICLE_SETUP", 2),
            ("FORCE_REALISTIC_DRIVING_AIDS", 4),
            ("ABS_ALLOWED", 8),
            ("SC_ALLOWED", 16),
            ("TCS_ALLOWED", 32),
            ("FORCE_SAME_VEHICLE_CLASS", 64),
            ("FORCE_IDENTICAL_VEHICLES", 128),
            ("FILL_SESSION_WITH_AI", 256),
            ("AUTO_START_ENGINE", 512),
            ("TIMED_RACE", 1024),
            ("PIT_SPEED_LIMITER", 2048),
            ("PASSWORD_PROTECTED", 4096),
            ("MECHANICAL_FAILURES", 8192),
        ]),
        fetched_at: 1_700_000_000,
    }
}

/// The default flags' sum in [`lists`].
const DEFAULT_FLAGS: i64 = 2 + 4 + 8 + 16 + 32 + 256 + 512 + 2048;

fn server_controlled() -> ServerSetup {
    ServerSetup {
        server_controls_setup: true,
        session: SessionSetup {
            track: Some(Pick { id: 101, name: "Interlagos GP".into() }),
            ..SessionSetup::default()
        },
        ..ServerSetup::default()
    }
}

fn places(dir: &Path) -> CfgPlaces {
    CfgPlaces::in_folder(dir)
}

// ── Folder and machine settings ──────────────────────────────────────────────────────────────

#[test]
fn test_the_settings_folder_sits_beside_config_json() {
    let config = Path::new(r"C:\Users\me\AppData\ams2\config.json");
    assert_eq!(folder(config), Path::new(r"C:\Users\me\AppData\ams2\server_settings"));
}

#[test]
fn test_a_pasted_install_folder_is_tidied() {
    assert_eq!(normalize_install("   "), None);
    assert_eq!(normalize_install("\"\""), None);
    assert_eq!(
        normalize_install(r#" "D:\Steam\steamapps\common\Automobilista 2 - Dedicated Server\" "#),
        Some(r"D:\Steam\steamapps\common\Automobilista 2 - Dedicated Server".into())
    );
    // The exe's own path, as Explorer's "Copy as path" gives it, means its folder.
    assert_eq!(
        normalize_install(r#""D:\Server\DedicatedServerCmd.exe""#),
        Some(r"D:\Server".into())
    );
    assert_eq!(normalize_install(r"D:\Server\dedicatedservercmd.EXE"), Some(r"D:\Server".into()));
}

#[test]
fn test_machine_defaults_are_the_servers_own_ports_and_pass() {
    let m = MachineSettings::default();
    assert_eq!(
        (m.steam_port, m.host_port, m.query_port, m.http_api_port),
        (8766, 27015, 27016, 9000)
    );
    assert_eq!(check_machine(&m, 8080), Ok(()));
    assert_eq!(m.install(), None);
    assert_eq!(m.exe(), None);
}

#[test]
fn test_machine_settings_that_cannot_work_are_refused() {
    let ok = MachineSettings::default();
    let refused = |m: MachineSettings| check_machine(&m, 8080).unwrap_err();

    let e = refused(MachineSettings { query_port: 27015, ..ok.clone() });
    assert!(e.contains("27015") && e.contains("twice"), "{e}");
    assert!(refused(MachineSettings { steam_port: 0, ..ok.clone() }).contains("1 to 65535"));
    assert!(refused(MachineSettings { bind_ip: "my pc".into(), ..ok.clone() }).contains("IP"));
    assert_eq!(
        check_machine(&MachineSettings { bind_ip: " 192.168.1.10 ".into(), ..ok.clone() }, 8080),
        Ok(())
    );
    // The HTTP API may not take the port the app itself serves on.
    let e = check_machine(&MachineSettings { http_api_port: 8080, ..ok.clone() }, 8080).unwrap_err();
    assert!(e.contains("8080"), "{e}");

    let dir = tmp_dir("no_exe");
    let e = refused(MachineSettings { install_dir: Some(dir.display().to_string()), ..ok.clone() });
    assert!(e.contains(EXE), "{e}");
    fs::write(dir.join(EXE), b"").unwrap();
    let m = MachineSettings { install_dir: Some(dir.display().to_string()), ..ok };
    assert_eq!(check_machine(&m, 8080), Ok(()));
    assert_eq!(m.exe(), Some(dir.join(EXE)));
    fs::remove_dir_all(&dir).ok();
}

// ── Checking a setup ─────────────────────────────────────────────────────────────────────────

#[test]
fn test_the_default_setup_is_valid_and_lets_the_host_decide() {
    let s = ServerSetup::default();
    assert!(!s.server_controls_setup);
    assert_eq!(check_setup(&s, None), Ok(()));
    assert_eq!(check_setup(&s, Some(&lists())), Ok(()));
    assert_eq!(check_setup(&server_controlled(), Some(&lists())), Ok(()));
}

#[test]
fn test_text_the_config_cannot_hold_is_refused() {
    let with = |name: &str, password: &str| ServerSetup {
        server_name: name.into(),
        password: password.into(),
        ..ServerSetup::default()
    };
    assert!(check_setup(&with("  ", ""), None).unwrap_err().contains("cannot be empty"));
    assert!(check_setup(&with("My \"best\" server", ""), None).is_err());
    assert!(check_setup(&with("Server", r"pass\word"), None).is_err());
    assert!(check_setup(&with("Server", "line\nbreak"), None).is_err());
    assert!(check_setup(&with(&"x".repeat(64), ""), None).unwrap_err().contains("63"));
    assert_eq!(check_setup(&with(&"x".repeat(63), "ünïcödé ok"), None), Ok(()));
}

#[test]
fn test_ranges_are_checked_and_the_session_only_when_the_server_decides_it() {
    let refused = |s: ServerSetup| check_setup(&s, None).is_err();
    assert!(refused(ServerSetup { max_players: 0, ..ServerSetup::default() }));
    assert!(refused(ServerSetup { max_players: 33, ..ServerSetup::default() }));

    // A host-decided setup keeps whatever session it has; nothing in it is used.
    let host = ServerSetup {
        session: SessionSetup {
            grid_size: 0,
            race_length: 0,
            race: StageSetup { start_hour: 99, ..StageSetup::default() },
            ..SessionSetup::default()
        },
        ..ServerSetup::default()
    };
    assert_eq!(check_setup(&host, None), Ok(()));
    let mut server = host;
    server.server_controls_setup = true;
    assert!(refused(server));

    let session = |f: fn(&mut SessionSetup)| {
        let mut s = server_controlled();
        f(&mut s.session);
        s
    };
    // The grid holds every player.
    let e = check_setup(&session(|s| s.grid_size = 20), None).unwrap_err();
    assert!(e.contains("24"), "{e}");
    assert!(refused(session(|s| s.grid_size = 33)));
    assert!(refused(session(|s| s.race_length = 0)));
    assert!(refused(session(|s| s.race_length = 501)));
    assert!(refused(session(|s| s.practice_minutes = 601)));
    assert!(refused(session(|s| s.ai_difficulty = 101)));
    assert!(refused(session(|s| s.race.start_hour = 24)));
    assert!(!refused(session(|s| s.practice.weather_slots = 0)));
    assert!(refused(session(|s| s.practice.time_progression = 61)));
    assert!(!refused(session(|s| s.race.weather_progression = 60)));
    assert!(refused(session(|s| s.qualify_stint_limit = 16)));
    assert!(refused(session(|s| s.qualify_lap_limit = 2)));
    assert!(!refused(session(|s| s.qualify_lap_limit = 3)));
    assert!(refused(session(|s| s.mandatory_pit_stop_tyres = 5)));
    assert!(refused(session(|s| s.allowed_cuts = 51)));
    assert!(refused(session(|s| s.pit_speed_limit = 30)));
    assert!(!refused(session(|s| s.pit_speed_limit = 40)));
    assert!(refused(session(|s| s.min_strength = 99)));
    assert!(refused(session(|s| s.min_strength = 5001)));
    assert!(refused(session(|s| s.race_date = Some("2023-02-29".into()))));
    assert!(!refused(session(|s| s.race_date = Some("2024-02-29".into()))));
    // A formation lap without a rolling start is kept, not refused: it simply does not count.
    assert!(!refused(session(|s| s.formation_lap = true)));

    // A sentence names the session whose setting is wrong.
    let e = check_setup(&session(|s| s.qualifying.weather_slots = 5), None).unwrap_err();
    assert!(e.starts_with("Qualifying weather"), "{e}");
}

#[test]
fn test_a_race_date_is_a_real_day() {
    assert_eq!(race_date("1987-11-15"), Ok((1987, 11, 15)));
    assert_eq!(race_date(" 2000-02-29 "), Ok((2000, 2, 29)));
    for bad in ["", "1987-11", "1987-11-31", "1900-02-29", "1899-12-31", "2101-01-01", "87-1-1x"] {
        let e = race_date(bad).unwrap_err();
        assert!(e.contains("YYYY-MM-DD"), "{bad}: {e}");
    }
}

#[test]
fn test_a_multi_class_grid_races_two_to_four_different_classes() {
    let refused = |classes: Vec<Pick>| {
        let mut s = server_controlled();
        s.session.cars = Cars::Classes { classes };
        check_setup(&s, None).err()
    };
    let class = |id: i64| Pick { id, name: format!("Class {id}") };
    assert!(refused(vec![class(1)]).unwrap().contains("2 to 4"));
    assert!(refused(vec![class(1), class(2), class(3), class(4), class(5)]).is_some());
    assert!(refused(vec![class(1), class(2), class(1)]).unwrap().contains("Class 1"));
    assert_eq!(refused(vec![class(1), class(2), class(3), class(4)]), None);
}

#[test]
fn test_with_lists_a_setup_must_name_what_the_server_knows() {
    let l = lists();
    let mut s = server_controlled();
    s.session.damage = "EXPLOSIVE".into();
    let e = check_setup(&s, Some(&l)).unwrap_err();
    assert!(e.contains("EXPLOSIVE"), "{e}");
    // Without lists the same setup can still be saved; Start refuses it later.
    assert_eq!(check_setup(&s, None), Ok(()));
    // Lists with no tracks or flags are not lists to judge by.
    assert_eq!(check_setup(&s, Some(&ServerLists::default())), Ok(()));
}

// ── Session attributes ───────────────────────────────────────────────────────────────────────

#[test]
fn test_session_attributes_turn_names_into_the_servers_numbers() {
    let a = session_attributes(&server_controlled(), &lists()).unwrap();
    assert_eq!(a["ServerControlsTrack"], 1);
    assert_eq!(a["TrackId"], 101);
    assert_eq!(a["ServerControlsVehicleClass"], 0);
    assert_eq!(a["ServerControlsVehicle"], 0);
    assert_eq!(a["Flags"], DEFAULT_FLAGS);
    assert_eq!(a["GridSize"], 24);
    assert_eq!(a["MaxPlayers"], 24);
    assert_eq!(a["OpponentDifficulty"], 50);
    assert_eq!(a["PracticeLength"], 10);
    assert_eq!(a["QualifyLength"], 10);
    assert_eq!(a["RaceLength"], 10);
    assert_eq!(a["DamageType"], 3);
    assert_eq!(a["TireWearType"], 3);
    assert_eq!(a["FuelUsageType"], 1);
    assert_eq!(a["PenaltiesType"], 1);
    assert_eq!(a["AllowedViews"], 0);
    for stage in ["Practice", "Qualify", "Race"] {
        assert_eq!(a[&format!("{stage}DateHour")], 14, "{stage}");
        assert_eq!(a[&format!("{stage}DateProgression")], 0, "{stage}");
        assert_eq!(a[&format!("{stage}WeatherProgression")], 0, "{stage}");
        assert_eq!(a[&format!("{stage}WeatherSlots")], 1, "{stage}");
        assert_eq!(a[&format!("{stage}LiveTrackPreset")], 0, "{stage}");
        for slot in 1..=4 {
            assert_eq!(a[&format!("{stage}WeatherSlot{slot}")], 100, "{stage} {slot}");
        }
    }
    // Every other default is what a server holds with nothing set.
    for (key, value) in [
        ("DamageScale", 0),
        ("DamageRandomFailures", 0),
        ("ManualPitStops", 0),
        ("GridLayout", 0),
        ("QualifyPrivateSession", 0),
        ("RaceScheduledFullCourseYellow", 0),
        ("MinimumOnlineRank", 0),
        ("MinimumOnlineStrength", 100),
        ("MultiClassSlots", 0),
        ("RaceExtraLap", 0),
        ("QualifyStintLimit", 0),
        ("QualifyLapLimit", 0),
        ("RaceRollingStart", 0),
        ("RaceFormationLap", 0),
        ("RaceMandatoryPitStops", 0),
        ("RaceMandatoryPitStopsMinTyres", 0),
        ("DisablePitstopRefuelling", 0),
        ("AllowedCutsBeforePenalty", 0),
        ("DriveThroughPenalty", 0),
        ("PitWhiteLinePenalty", 0),
        ("FullCourseYellows", 0),
        ("PitSpeedLimit", 0),
        ("AutoAdvanceSession", 0),
    ] {
        assert_eq!(a[key], value, "{key}");
    }
    // No date: the track's own.
    assert!(a.get("RaceDateYear").is_none());
}

#[test]
fn test_each_session_has_its_own_clock_and_weather() {
    let mut s = server_controlled();
    s.session.practice = StageSetup {
        start_hour: 9,
        time_progression: 5,
        weather_slots: 0,
        live_track: "Heavy Rubber".into(),
        ..StageSetup::default()
    };
    s.session.qualifying.weather = vec!["LightRain".into(); 4];
    s.session.qualifying.weather_progression = 10;
    s.session.race = StageSetup {
        start_hour: 18,
        time_progression: 60,
        weather_slots: 2,
        weather: vec!["Clear".into(), "Storm".into()],
        weather_progression: 2,
        live_track: "Wet".into(),
    };
    let a = session_attributes(&s, &lists()).unwrap();
    assert_eq!(a["PracticeDateHour"], 9);
    assert_eq!(a["PracticeDateProgression"], 5);
    assert_eq!(a["PracticeWeatherSlots"], 0);
    assert!(a.get("PracticeWeatherSlot1").is_none(), "the real weather needs no slots");
    assert_eq!(a["PracticeLiveTrackPreset"], 6);
    assert_eq!(a["QualifyDateHour"], 14);
    assert_eq!(a["QualifyWeatherSlot1"], 200);
    assert_eq!(a["QualifyWeatherProgression"], 10);
    assert_eq!(a["RaceDateHour"], 18);
    assert_eq!(a["RaceDateProgression"], 60);
    assert_eq!(a["RaceWeatherSlot1"], 100);
    assert_eq!(a["RaceWeatherSlot2"], 300);
    assert_eq!(a["RaceWeatherProgression"], 2);
    assert_eq!(a["RaceLiveTrackPreset"], 1);
}

#[test]
fn test_race_rules_become_the_servers_switches() {
    let mut s = server_controlled();
    let ss = &mut s.session;
    ss.timed_race = true;
    ss.extra_lap = true;
    ss.race_date = Some("1987-11-15".into());
    ss.rolling_start = true;
    ss.formation_lap = true;
    ss.mandatory_pit_stop = true;
    ss.mandatory_pit_stop_tyres = 4;
    ss.refuelling = false;
    ss.drive_through_penalty = true;
    ss.pit_exit_penalty = true;
    ss.full_course_yellows = true;
    ss.auto_advance = true;
    ss.allowed_cuts = 3;
    ss.pit_speed_limit = 60;
    ss.qualify_stint_limit = 2;
    ss.qualify_lap_limit = 5;
    ss.min_strength = 1500;
    ss.damage_scale = "HIGH".into();
    ss.pit_control = "Manual".into();
    ss.grid_order = "PlayerLast".into();
    ss.private_qualifying = "Solo".into();
    ss.scheduled_fcy = "50%".into();
    ss.min_safety_rank = "B".into();
    let a = session_attributes(&s, &lists()).unwrap();
    for (key, value) in [
        ("RaceExtraLap", 1),
        ("RaceDateYear", 1987),
        ("RaceDateMonth", 11),
        ("RaceDateDay", 15),
        ("RaceRollingStart", 1),
        ("RaceFormationLap", 1),
        ("RaceMandatoryPitStops", 1),
        ("RaceMandatoryPitStopsMinTyres", 4),
        ("DisablePitstopRefuelling", 1),
        ("DriveThroughPenalty", 1),
        ("PitWhiteLinePenalty", 1),
        ("FullCourseYellows", 1),
        ("AutoAdvanceSession", 1),
        ("AllowedCutsBeforePenalty", 3),
        ("PitSpeedLimit", 60),
        ("QualifyStintLimit", 2),
        ("QualifyLapLimit", 5),
        ("MinimumOnlineStrength", 1500),
        ("DamageScale", 2),
        ("ManualPitStops", 1),
        ("GridLayout", 3),
        ("QualifyPrivateSession", 1),
        ("RaceScheduledFullCourseYellow", 2),
        ("MinimumOnlineRank", 6),
    ] {
        assert_eq!(a[key], value, "{key}");
    }

    // What counts only with another setting is sent off without it.
    s.session.rolling_start = false;
    s.session.mandatory_pit_stop = false;
    let a = session_attributes(&s, &lists()).unwrap();
    assert_eq!(a["RaceFormationLap"], 0);
    assert_eq!(a["RaceMandatoryPitStopsMinTyres"], 0);
}

/// Lists cached before the app asked for an enum have no such list: the attribute is left out,
/// so the server keeps its own value, rather than the start being refused.
#[test]
fn test_an_enum_the_cached_lists_lack_is_left_to_the_server() {
    let mut l = lists();
    l.enums.remove("livetrack_preset");
    l.enums.remove("grid_positions");
    let a = session_attributes(&server_controlled(), &l).unwrap();
    assert!(a.get("RaceLiveTrackPreset").is_none());
    assert!(a.get("GridLayout").is_none());
    assert_eq!(a["RaceDateHour"], 14);
    // A name the list does have no value for is still refused.
    let mut s = server_controlled();
    s.session.damage_scale = "BRUTAL".into();
    assert!(session_attributes(&s, &l).unwrap_err().contains("BRUTAL"));
}

#[test]
fn test_names_match_in_any_case() {
    let mut s = server_controlled();
    s.session.damage = "full".into();
    s.session.allowed_views = "cockpithelmet".into();
    s.session.flags = vec!["abs_allowed".into()];
    let a = session_attributes(&s, &lists()).unwrap();
    assert_eq!(a["DamageType"], 3);
    assert_eq!(a["AllowedViews"], 1);
    assert_eq!(a["Flags"], 8);
}

#[test]
fn test_the_car_rule_sets_both_halves_of_the_restriction() {
    let l = lists();
    let mut s = server_controlled();
    s.session.cars = Cars::Class(Pick { id: 7, name: "GT3".into() });
    let a = session_attributes(&s, &l).unwrap();
    assert_eq!(a["ServerControlsVehicleClass"], 1);
    assert_eq!(a["VehicleClassId"], 7);
    assert_eq!(a["ServerControlsVehicle"], 0);
    assert_eq!(a["Flags"], DEFAULT_FLAGS + 64);

    s.session.cars = Cars::Car(Pick { id: 900, name: "Car A".into() });
    let a = session_attributes(&s, &l).unwrap();
    assert_eq!(a["ServerControlsVehicle"], 1);
    assert_eq!(a["VehicleModelId"], 900);
    assert_eq!(a["ServerControlsVehicleClass"], 0);
    assert_eq!(a["Flags"], DEFAULT_FLAGS + 128);
}

#[test]
fn test_a_multi_class_grid_names_its_main_class_and_the_rest_in_slots() {
    let mut l = lists();
    l.classes.push(VehicleClass { id: 8, name: "GT4".into(), label: "GT4".into() });
    l.classes.push(VehicleClass { id: 9, name: "TCR".into(), label: "TCR".into() });
    l.flags.push(EnumValue { value: 16384, name: "FORCE_MULTI_VEHICLE_CLASS".into() });
    let mut s = server_controlled();
    s.session.cars = Cars::Classes {
        classes: vec![
            Pick { id: 7, name: "GT3".into() },
            Pick { id: 8, name: "GT4".into() },
            Pick { id: 9, name: "TCR".into() },
        ],
    };
    let a = session_attributes(&s, &l).unwrap();
    assert_eq!(a["ServerControlsVehicleClass"], 1);
    assert_eq!(a["VehicleClassId"], 7);
    assert_eq!(a["MultiClassSlots"], 2);
    assert_eq!(a["MultiClassSlot1"], 8);
    assert_eq!(a["MultiClassSlot2"], 9);
    assert!(a.get("MultiClassSlot3").is_none());
    assert_eq!(a["ServerControlsVehicle"], 0);
    assert_eq!(a["Flags"], DEFAULT_FLAGS + 16384);

    s.session.cars = Cars::Classes {
        classes: vec![Pick { id: 7, name: "GT3".into() }, Pick { id: 3, name: "Gone".into() }],
    };
    assert!(session_attributes(&s, &l).unwrap_err().contains("Gone"));

    let v = serde_json::to_value(Cars::Classes { classes: vec![Pick { id: 7, name: "GT3".into() }] })
        .unwrap();
    assert_eq!(v, serde_json::json!({"kind": "classes", "classes": [{"id": 7, "name": "GT3"}]}));
}

#[test]
fn test_flags_the_app_sets_itself_are_never_taken_from_the_setup() {
    let mut s = server_controlled();
    s.session.flags = ["FORCE_SAME_VEHICLE_CLASS", "PASSWORD_PROTECTED", "TIMED_RACE", "ABS_ALLOWED"]
        .map(String::from)
        .to_vec();
    let a = session_attributes(&s, &lists()).unwrap();
    // Any car, a lap race: only ABS survives.
    assert_eq!(a["Flags"], 8);
    s.session.timed_race = true;
    assert_eq!(session_attributes(&s, &lists()).unwrap()["Flags"], 8 + 1024);
}

#[test]
fn test_what_the_server_does_not_list_is_refused_with_its_name() {
    let l = lists();
    let mut s = server_controlled();
    s.session.flags.push("TELEPORTS_ALLOWED".into());
    assert!(session_attributes(&s, &l).unwrap_err().contains("TELEPORTS_ALLOWED"));

    let mut s = server_controlled();
    s.session.track = Some(Pick { id: 555, name: "Old Track".into() });
    assert!(session_attributes(&s, &l).unwrap_err().contains("Old Track"));

    let mut s = server_controlled();
    s.session.cars = Cars::Car(Pick { id: 1, name: "Gone Car".into() });
    assert!(session_attributes(&s, &l).unwrap_err().contains("Gone Car"));

    let mut s = server_controlled();
    s.session.race.weather[2] = "Sandstorm".into();
    assert!(session_attributes(&s, &l).is_ok(), "slot 3 is not raced with one slot");
    s.session.race.weather_slots = 3;
    assert!(session_attributes(&s, &l).unwrap_err().contains("Sandstorm"));
}

#[test]
fn test_the_grid_cannot_outgrow_the_track() {
    let mut s = server_controlled();
    s.session.track = Some(Pick { id: 102, name: "Kart Park".into() });
    s.max_players = 8;
    s.session.grid_size = 16;
    let e = session_attributes(&s, &lists()).unwrap_err();
    assert!(e.contains("Kart Park") && e.contains("12"), "{e}");
    s.session.grid_size = 12;
    assert!(session_attributes(&s, &lists()).is_ok());
    // No track chosen: the host picks one, and the server then fits the grid to it.
    s.session.track = None;
    s.session.grid_size = 16;
    let a = session_attributes(&s, &lists()).unwrap();
    assert_eq!(a["ServerControlsTrack"], 0);
    assert!(a.get("TrackId").is_none());
}

#[test]
fn test_weather_slots_follow_the_count() {
    let mut s = server_controlled();
    s.session.race.weather_slots = 0;
    let a = session_attributes(&s, &lists()).unwrap();
    assert_eq!(a["RaceWeatherSlots"], 0);
    assert!(a.get("RaceWeatherSlot1").is_none(), "the real weather needs no slots");

    s.session.race.weather_slots = 2;
    s.session.race.weather = vec!["LightRain".into(), "Storm".into(), String::new()];
    let a = session_attributes(&s, &lists()).unwrap();
    assert_eq!(a["RaceWeatherSlot1"], 200);
    assert_eq!(a["RaceWeatherSlot2"], 300);
    // Slots beyond the count repeat the first, so the server is never sent a gap.
    assert_eq!(a["RaceWeatherSlot3"], 200);
    assert_eq!(a["RaceWeatherSlot4"], 200);
}

// ── server.cfg ───────────────────────────────────────────────────────────────────────────────

/// The `key : value` lines of a built config, values parsed back as JSON.
fn cfg_entries(cfg: &str) -> Vec<(String, serde_json::Value)> {
    let mut out = Vec::new();
    let mut lines = cfg.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim().is_empty() || line.starts_with("//") {
            continue;
        }
        let (key, value) = line.split_once(" : ").unwrap_or_else(|| panic!("not key : value: {line}"));
        let mut text = value.to_string();
        // sessionAttributes is a pretty-printed object over several lines.
        if text == "{" {
            for more in lines.by_ref() {
                text.push('\n');
                text.push_str(more);
                if more == "}" {
                    break;
                }
            }
        }
        let parsed = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{key}: {e}: {text}"));
        out.push((key.to_string(), parsed));
    }
    out
}

fn entry<'a>(entries: &'a [(String, serde_json::Value)], key: &str) -> &'a serde_json::Value {
    &entries
        .iter()
        .find(|(k, _)| k == key)
        .unwrap_or_else(|| panic!("no {key}"))
        .1
}

#[test]
fn test_a_host_decided_cfg_is_the_servers_own_format() {
    let dir = tmp_dir("cfg_host");
    let machine = MachineSettings { bind_ip: "192.168.1.10".into(), ..MachineSettings::default() };
    let setup = ServerSetup { password: "secret".into(), max_players: 16, ..ServerSetup::default() };
    let cfg = build_cfg("Sunday GT3", &machine, &setup, None, &places(&dir)).unwrap();
    assert!(cfg.starts_with("// Written by AMS2 Career from the server setup \"Sunday GT3\""));
    let e = cfg_entries(&cfg);
    assert_eq!(e.len(), 31, "{cfg}");
    assert_eq!(entry(&e, "name"), "AMS2 Career server");
    assert_eq!(entry(&e, "password"), "secret");
    assert_eq!(entry(&e, "secure"), true);
    assert_eq!(entry(&e, "maxPlayerCount"), 16);
    assert_eq!(entry(&e, "bindIP"), "192.168.1.10");
    assert_eq!(entry(&e, "steamPort"), 8766);
    assert_eq!(entry(&e, "hostPort"), 27015);
    assert_eq!(entry(&e, "queryPort"), 27016);
    assert_eq!(entry(&e, "controlGameSetup"), false);
    // The API the app reads from is always on, and never reachable from outside.
    assert_eq!(entry(&e, "enableHttpApi"), true);
    assert_eq!(entry(&e, "httpApiInterface"), "127.0.0.1");
    assert_eq!(entry(&e, "httpApiPort"), 9000);
    // sms_rotate would replace the session with its own sample rotation.
    assert!(!cfg.contains("sms_rotate"));
    assert_eq!(entry(&e, "luaApiAddons"), &serde_json::json!(["sms_base", "sms_motd", "sms_stats"]));
    // The addon data stays in the settings folder, in forward slashes.
    let lua_config = entry(&e, "luaConfigRoot").as_str().unwrap();
    assert!(!lua_config.contains('\\'), "{lua_config}");
    assert!(lua_config.ends_with("/lua_config"), "{lua_config}");
    assert!(entry(&e, "luaOutputRoot").as_str().unwrap().ends_with("/lua_output"));
    assert!(!cfg.contains("sessionAttributes"));
    fs::remove_dir_all(&dir).ok();
}

/// Two regressions, both seen on a real server. Without `httpApiAccessFilters` there are no
/// rules, and every private request — the status, the server's own web page — was refused even
/// from 127.0.0.1. With the sample's `ip-accept 127.0.0.1/32` the rule never matched, and the
/// `reject` behind it dropped each request without an answer. Every level accepts; binding the
/// API to 127.0.0.1 is what keeps it on this computer.
#[test]
fn test_the_cfg_lets_this_computer_and_nothing_else_use_the_api() {
    let dir = tmp_dir("cfg_access");
    let cfg = build_cfg("x", &MachineSettings::default(), &ServerSetup::default(), None, &places(&dir))
        .unwrap();
    let e = cfg_entries(&cfg);
    let accept = serde_json::json!([{ "type": "accept" }]);
    let filters = entry(&e, "httpApiAccessFilters");
    assert_eq!(filters["public"], accept, "the lists");
    assert_eq!(filters["private"], accept, "the status, the web page");
    assert_eq!(filters["admin"], accept, "changing a running session");
    assert!(!cfg.contains("ip-accept"), "it never matched on a real server");
    assert_eq!(entry(&e, "httpApiInterface"), "127.0.0.1", "the only thing keeping it local");
    // No accounts and no remapped levels: nothing a password could open from outside.
    for key in ["httpApiAccessLevels", "httpApiUsers", "httpApiGroups", "httpApiExtraHeaders"] {
        assert_eq!(entry(&e, key), &serde_json::json!({}), "{key}");
    }
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_a_server_decided_cfg_carries_the_session() {
    let dir = tmp_dir("cfg_server");
    let mut setup = server_controlled();
    setup.max_players = 10;
    setup.session.grid_size = 20;
    let cfg = build_cfg("Race night", &MachineSettings::default(), &setup, Some(&lists()), &places(&dir))
        .unwrap();
    let e = cfg_entries(&cfg);
    assert_eq!(e.len(), 32);
    assert_eq!(entry(&e, "controlGameSetup"), true);
    // The session never holds more than the grid, so the grid is the server's limit.
    assert_eq!(entry(&e, "maxPlayerCount"), 20);
    let attrs = entry(&e, "sessionAttributes");
    assert_eq!(attrs["TrackId"], 101);
    assert_eq!(attrs["GridSize"], 20);
    assert_eq!(attrs["MaxPlayers"], 10);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_a_server_decided_cfg_needs_the_lists() {
    let dir = tmp_dir("cfg_nolists");
    let m = MachineSettings::default();
    let s = server_controlled();
    assert_eq!(build_cfg("x", &m, &s, None, &places(&dir)), Err(NO_LISTS.to_string()));
    assert_eq!(
        build_cfg("x", &m, &s, Some(&ServerLists::default()), &places(&dir)),
        Err(NO_LISTS.to_string())
    );
    // And a setup that fails its checks never becomes a config.
    let bad = ServerSetup { server_name: String::new(), ..ServerSetup::default() };
    assert!(build_cfg("x", &m, &bad, None, &places(&dir)).is_err());
    fs::remove_dir_all(&dir).ok();
}

// ── Handicaps ────────────────────────────────────────────────────────────────────────────────

fn with_handicaps() -> ServerSetup {
    ServerSetup {
        handicaps: Handicaps {
            default_ballast_kg: 5,
            drivers: vec![
                DriverHandicap {
                    steam_id: "76561198000000001".into(),
                    name: "Ana".into(),
                    ballast_kg: 20,
                    power: 1.025,
                    drag: 1.0,
                },
                DriverHandicap {
                    steam_id: " 76561198000000002 ".into(),
                    name: "Ben".into(),
                    ballast_kg: 0,
                    power: 0.985,
                    drag: 1.05,
                },
            ],
            ..Handicaps::default()
        },
        ..ServerSetup::default()
    }
}

#[test]
fn test_handicap_files_have_the_samples_shape_and_the_cfg_names_them() {
    let dir = tmp_dir("handicaps");
    let setup = with_handicaps();
    assert_eq!(check_setup(&setup, None), Ok(()));
    let files = handicap_files(&setup, &places(&dir));
    assert_eq!(files.len(), 3);
    let parsed = |i: usize| serde_json::from_str::<serde_json::Value>(&files[i].1).unwrap();
    assert_eq!(files[0].0, dir.join("driver_ballast.json"));
    assert_eq!(
        parsed(0),
        serde_json::json!({"enabled": true, "defaultBallastKg": 5,
            "drivers": {"76561198000000001": 20, "76561198000000002": 0}})
    );
    assert_eq!(parsed(1)["defaultPowerScalar"], 1.0);
    assert_eq!(parsed(1)["drivers"]["76561198000000001"], 1.025);
    assert_eq!(parsed(2)["defaultDragScalar"], 1.0);
    assert_eq!(parsed(2)["drivers"]["76561198000000002"], 1.05);

    // The config names the files by absolute path, whoever sets up the session.
    let cfg = build_cfg("x", &MachineSettings::default(), &setup, None, &places(&dir)).unwrap();
    let e = cfg_entries(&cfg);
    assert_eq!(e.len(), 34);
    let ballast = entry(&e, "ballastFile").as_str().unwrap();
    assert!(ballast.ends_with("/driver_ballast.json") && !ballast.contains('\\'), "{ballast}");
    assert!(entry(&e, "powerScalarFile").as_str().unwrap().ends_with("/driver_power_scalar.json"));
    assert!(entry(&e, "dragScalarFile").as_str().unwrap().ends_with("/driver_drag_scalar.json"));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_no_handicap_writes_no_files_and_no_keys() {
    let dir = tmp_dir("no_handicaps");
    let setup = ServerSetup::default();
    assert!(!setup.handicaps.in_use());
    assert!(handicap_files(&setup, &places(&dir)).is_empty());
    let cfg = build_cfg("x", &MachineSettings::default(), &setup, None, &places(&dir)).unwrap();
    assert!(!cfg.contains("ballastFile") && !cfg.contains("ScalarFile"));
    // A default of its own alone is a handicap.
    assert!(Handicaps { default_drag: 1.02, ..Handicaps::default() }.in_use());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_handicaps_the_server_would_not_race_are_refused() {
    let refused = |f: fn(&mut Handicaps)| {
        let mut s = with_handicaps();
        f(&mut s.handicaps);
        check_setup(&s, None).err()
    };
    assert!(refused(|h| h.drivers[0].power = 1.11).unwrap().contains("0.9 to 1.1"));
    assert!(refused(|h| h.drivers[1].drag = 0.89).unwrap().contains("Ben"));
    assert!(refused(|h| h.default_power = 2.0).unwrap().contains("Everyone else"));
    assert!(refused(|h| h.drivers[0].ballast_kg = 501).is_some());
    assert!(refused(|h| h.drivers[0].steam_id = "ana".into()).unwrap().contains("Steam ID"));
    assert!(refused(|h| h.drivers[0].steam_id = String::new()).is_some());
    assert!(refused(|h| h.drivers[1].steam_id = "76561198000000001".into())
        .unwrap()
        .contains("twice"));
    assert!(refused(|h| h.drivers[0].name = "A \"quote\"".into()).is_some());
    assert_eq!(refused(|h| h.drivers[0].power = 1.1), None);
}

// ── Files ────────────────────────────────────────────────────────────────────────────────────

#[test]
fn test_setup_files_round_trip_and_list_in_any_case_order() {
    let dir = tmp_dir("files");
    assert!(list_setups(&dir).is_empty(), "no setups folder is no setups");
    let mut s = server_controlled();
    s.session.cars = Cars::Class(Pick { id: 7, name: "GT3".into() });
    write_setup(&dir, "sunday", &s).unwrap();
    write_setup(&dir, "Endurance", &ServerSetup::default()).unwrap();
    write_setup(&dir, "GT3 night", &ServerSetup::default()).unwrap();
    fs::write(dir.join("setups").join("notes.txt"), "not a setup").unwrap();

    let names: Vec<String> = list_setups(&dir).into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["Endurance", "GT3 night", "sunday"]);
    assert_eq!(read_setup(&dir, "sunday"), Ok(Some(s)));
    assert_eq!(read_setup(&dir, "missing"), Ok(None));
    assert_eq!(existing_name(&dir, "SUNDAY"), Some("sunday".into()));
    assert_eq!(existing_name(&dir, "monday"), None);

    rename_setup(&dir, "sunday", "Sunday GT3").unwrap();
    assert_eq!(existing_name(&dir, "sunday gt3"), Some("Sunday GT3".into()));
    delete_setup(&dir, "Endurance").unwrap();
    let names: Vec<String> = list_setups(&dir).into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["GT3 night", "Sunday GT3"]);
    // Written atomically: no temp file is left behind.
    assert!(fs::read_dir(dir.join("setups")).unwrap().flatten().all(|e| {
        !e.file_name().to_string_lossy().ends_with(".tmp")
    }));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_the_car_rule_is_stored_readably() {
    let s = SessionSetup {
        cars: Cars::Class(Pick { id: 7, name: "GT3".into() }),
        ..SessionSetup::default()
    };
    let v = serde_json::to_value(&s).unwrap();
    assert_eq!(v["cars"], serde_json::json!({"kind": "class", "id": 7, "name": "GT3"}));
    assert_eq!(serde_json::to_value(Cars::Any).unwrap(), serde_json::json!({"kind": "any"}));
}

#[test]
fn test_a_setup_missing_fields_loads_with_the_defaults() {
    let dir = tmp_dir("partial");
    fs::create_dir_all(dir.join("setups")).unwrap();
    fs::write(
        dir.join("setups").join("old.json"),
        "\u{feff}{\"server_name\": \"Old\", \"session\": {\"race_length\": 30, \
         \"start_hour\": 18, \"weather_slots\": 2, \"weather\": [\"Storm\"]}}",
    )
    .unwrap();
    let s = read_setup(&dir, "old").unwrap().unwrap();
    assert_eq!(s.server_name, "Old");
    assert_eq!(s.max_players, 24);
    assert_eq!(s.session.race_length, 30);
    assert_eq!(s.session.damage, "FULL");
    // The first version's race-only time and weather become the race's; the other sessions
    // start from the defaults.
    assert_eq!(s.session.race.start_hour, 18);
    assert_eq!(s.session.race.weather_slots, 2);
    assert_eq!(s.session.race.weather, ["Storm"]);
    assert_eq!(s.session.race.time_progression, 0);
    assert_eq!(s.session.practice, StageSetup::default());
    assert_eq!(s.session.qualifying, StageSetup::default());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_a_setup_that_cannot_be_read_is_listed_and_never_written_over() {
    let dir = tmp_dir("broken_setup");
    fs::create_dir_all(dir.join("setups")).unwrap();
    let path = dir.join("setups").join("Broken.json");
    fs::write(&path, "{ not json").unwrap();
    let listed = list_setups(&dir);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Broken");
    assert!(listed[0].error.is_some());
    assert!(read_setup(&dir, "Broken").is_err());
    let e = write_setup(&dir, "Broken", &ServerSetup::default()).unwrap_err();
    assert!(e.contains("refusing to overwrite"), "{e}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_machine_settings_default_when_missing_and_are_never_written_over_when_broken() {
    let dir = tmp_dir("machine");
    assert_eq!(read_machine(&dir), Ok(MachineSettings::default()));
    assert!(!machine_path(&dir).exists(), "reading never writes");

    let m = MachineSettings { selected: Some("Sunday".into()), ..MachineSettings::default() };
    write_machine(&dir, &m).unwrap();
    assert_eq!(read_machine(&dir), Ok(m.clone()));

    // A BOM, as Notepad writes one, is fine.
    let text = fs::read_to_string(machine_path(&dir)).unwrap();
    fs::write(machine_path(&dir), format!("\u{feff}{text}")).unwrap();
    assert_eq!(read_machine(&dir), Ok(m.clone()));

    fs::write(machine_path(&dir), "{\"steam_port\": \"eight\"}").unwrap();
    assert!(read_machine(&dir).is_err());
    assert!(write_machine(&dir, &m).is_err());
    assert_eq!(fs::read_to_string(machine_path(&dir)).unwrap(), "{\"steam_port\": \"eight\"}");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_the_lists_cache_is_replaced_even_when_broken() {
    let dir = tmp_dir("lists");
    assert_eq!(read_lists(&dir), None);
    fs::write(dir.join("lists.json"), "garbage").unwrap();
    assert_eq!(read_lists(&dir), None);
    write_lists(&dir, &lists()).unwrap();
    assert_eq!(read_lists(&dir), Some(lists()));
    fs::remove_dir_all(&dir).ok();
}
