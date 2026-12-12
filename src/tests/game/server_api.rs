use super::*;
use serde_json::json;
use std::net::TcpListener;

// ── Parsing the lists ────────────────────────────────────────────────────────────────────────

#[test]
fn test_lists_are_read_bare_or_wrapped_in_list() {
    let bare = json!([{"id": -559_038_737, "name": "Interlagos GP", "gridsize": 26}]);
    let wrapped = json!({"description": "tracks", "list": [{"id": 5, "name": "Kart", "grid_size": 12}]});
    assert_eq!(
        parse_tracks(&bare),
        vec![Track { id: -559_038_737, name: "Interlagos GP".into(), grid_size: 26 }]
    );
    assert_eq!(parse_tracks(&wrapped), vec![Track { id: 5, name: "Kart".into(), grid_size: 12 }]);
    assert!(parse_tracks(&json!({"nothing": true})).is_empty());
}

#[test]
fn test_items_without_an_id_or_a_name_are_skipped() {
    let v = json!([
        {"id": 1, "name": "Kept"},
        {"name": "No id"},
        {"id": 2, "name": "   "},
        {"id": 3},
        {"id": 4, "name": "No grid size"}
    ]);
    let tracks = parse_tracks(&v);
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[1].grid_size, 0);
}

#[test]
fn test_classes_use_value_and_prefer_the_translated_name_for_show() {
    let v = json!({"list": [
        {"value": 7, "name": "GT3", "translated_name": "GT3 2020"},
        {"value": 8, "name": "F-Classic"}
    ]});
    assert_eq!(
        parse_classes(&v),
        vec![
            VehicleClass { id: 7, name: "GT3".into(), label: "GT3 2020".into() },
            VehicleClass { id: 8, name: "F-Classic".into(), label: "F-Classic".into() },
        ]
    );
}

#[test]
fn test_vehicles_and_enums_parse() {
    let v = json!([{"id": 900, "name": "Car A", "class": "GT3"}, {"id": 901, "name": "Car B"}]);
    assert_eq!(
        parse_vehicles(&v),
        vec![
            Vehicle { id: 900, name: "Car A".into(), class: "GT3".into() },
            Vehicle { id: 901, name: "Car B".into(), class: String::new() },
        ]
    );
    let e = json!({"list": [{"value": 0, "name": "OFF"}, {"value": 3, "name": "FULL"}]});
    assert_eq!(
        parse_enum(&e),
        vec![EnumValue { value: 0, name: "OFF".into() }, EnumValue { value: 3, name: "FULL".into() }]
    );
}

#[test]
fn test_lookups_by_id_and_by_name_in_any_case() {
    let mut lists = ServerLists {
        tracks: vec![Track { id: 1, name: "A".into(), grid_size: 0 }],
        flags: vec![EnumValue { value: 8, name: "ABS_ALLOWED".into() }],
        ..Default::default()
    };
    lists
        .enums
        .insert("damage".into(), vec![EnumValue { value: 3, name: "FULL".into() }]);
    assert!(lists.is_usable());
    assert_eq!(lists.track(1).map(|t| t.name.as_str()), Some("A"));
    assert_eq!(lists.track(2), None);
    assert_eq!(lists.enum_value("damage", "full"), Some(3));
    assert_eq!(lists.enum_value("weather", "Clear"), None);
    assert_eq!(lists.flag_value("abs_allowed"), Some(8));
    lists.flags.clear();
    assert!(!lists.is_usable(), "no flags, no Flags attribute to write");
}

// ── The envelope and the status ──────────────────────────────────────────────────────────────

#[test]
fn test_the_envelope_is_unwrapped_and_a_refusal_reported() {
    assert_eq!(unwrap_envelope(json!({"result": "ok", "response": [1, 2]})), Ok(json!([1, 2])));
    assert_eq!(unwrap_envelope(json!([1, 2])), Ok(json!([1, 2])));
    let e = unwrap_envelope(json!({"result": "unauthorized"})).unwrap_err();
    assert!(e.contains("unauthorized"), "{e}");
}

/// The shape a real server answers `/api/session/status?attributes&members` with (unwrapped from
/// its envelope; ids and most attributes left out): flat, the server's state beside the session's
/// attributes and its members.
#[test]
fn test_status_reads_a_real_servers_flat_answer() {
    let mut lists = ServerLists::default();
    lists.tracks.push(Track { id: 101, name: "Adelaide_Historic".into(), grid_size: 26 });
    let v = json!({
        "state": "Running",
        "name": "AMS2 Career server",
        "joinable": true,
        "max_member_count": 25,
        "attributes": {
            "SessionState": "Race",
            "SessionStage": "Practice1",
            "SessionPhase": "Green",
            "TrackId": 101
        },
        "members": [
            {"index": 0, "state": "Connected", "name": "Ana", "host": true, "attributes": {"Ping": 12}}
        ],
        "participants": [{"attributes": {"Name": "Ana", "IsPlayer": 1}}, {"attributes": {"Name": "AI 1"}}]
    });
    let s = parse_status(&v, Some(&lists));
    assert_eq!(s.server_state, "Running");
    assert_eq!(s.connected_to_steam, None);
    assert_eq!(s.session_state.as_deref(), Some("Race"));
    assert_eq!(s.session_stage.as_deref(), Some("Practice1"));
    // People connected, not the AI on the grid.
    assert_eq!(s.players, ["Ana"]);
    assert!(s.connected.is_empty(), "no Steam ID was given");
    // With Steam IDs, as a string or a number.
    let v = json!({"members": [
        {"name": "Ana", "steamid": "76561198000000001"},
        {"name": "Ben", "steamid": 76561198000000002u64},
        {"name": "Cy", "steamid": "not an id"}
    ]});
    let ids: Vec<(String, String)> = parse_status(&v, None)
        .connected
        .into_iter()
        .map(|c| (c.name, c.steam_id))
        .collect();
    assert_eq!(
        ids,
        [
            ("Ana".to_string(), "76561198000000001".to_string()),
            ("Ben".to_string(), "76561198000000002".to_string())
        ]
    );
    assert_eq!(s.track.as_deref(), Some("Adelaide_Historic"));
}

#[test]
fn test_status_reads_an_answer_split_into_server_and_session_too() {
    let mut lists = ServerLists::default();
    lists.tracks.push(Track { id: 101, name: "Interlagos GP".into(), grid_size: 26 });
    let v = json!({
        "server": {"state": "Running", "connected_to_steam": true, "max_player_count": 24},
        "session": {
            "manager_state": "Hosting",
            "attributes": {"SessionState": "Race", "SessionStage": "Race1", "TrackId": 101},
            "members": [{"name": "Ana", "steamid": "1"}, {"name": "Ben", "steamid": "2"}]
        }
    });
    let s = parse_status(&v, Some(&lists));
    assert_eq!(s.server_state, "Running");
    assert_eq!(s.connected_to_steam, Some(true));
    assert_eq!(s.session_state.as_deref(), Some("Race"));
    assert_eq!(s.session_stage.as_deref(), Some("Race1"));
    assert_eq!(s.players, ["Ana", "Ben"]);
    assert_eq!(s.track.as_deref(), Some("Interlagos GP"));
    // Without lists the track has no name to show.
    assert_eq!(parse_status(&v, None).track, None);
}

#[test]
fn test_an_idle_server_reads_as_one_with_nobody_on_it() {
    let s = parse_status(
        &json!({"server": {"state": "Idle"}, "session": {"attributes": {"SessionState": "None"}}}),
        None,
    );
    assert_eq!(s.server_state, "Idle");
    assert_eq!(s.session_state, None);
    assert!(s.players.is_empty());
    let s = parse_status(
        &json!({"state": "Running", "attributes": {"SessionState": "None"}, "members": []}),
        None,
    );
    assert_eq!(s.server_state, "Running");
    assert_eq!(s.session_state, None);
    assert!(s.players.is_empty());
    assert_eq!(parse_status(&json!({}), None), SessionStatus::default());
}

// ── HTTP ─────────────────────────────────────────────────────────────────────────────────────

#[test]
fn test_a_response_body_is_cut_to_its_length_or_dechunked() {
    let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello and more";
    assert_eq!(parse_response(plain), Ok(b"hello".to_vec()));
    let open_ended = b"HTTP/1.0 200 OK\r\n\r\n{\"a\":1}";
    assert_eq!(parse_response(open_ended), Ok(b"{\"a\":1}".to_vec()));
    let chunked =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n6;ext=1\r\npedia \r\n0\r\n\r\n";
    assert_eq!(parse_response(chunked), Ok(b"Wikipedia ".to_vec()));
    let cut = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nA\r\nshort";
    assert!(parse_response(cut).is_err());
}

/// How the real server answers a request its access rules reject: by closing the connection.
/// Saying that, rather than "no complete answer", points at the config instead of the parser.
#[test]
fn test_a_connection_closed_without_an_answer_is_named_as_a_refusal() {
    let e = parse_response(b"").unwrap_err();
    assert!(e.contains("access rules refused"), "{e}");
    let e = parse_response(b"HTTP/1.1 200 OK\r\nContent-").unwrap_err();
    assert!(e.contains("no complete answer"), "{e}");
}

#[test]
fn test_only_a_200_is_an_answer() {
    let e = parse_response(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n").unwrap_err();
    assert!(e.contains("401"), "{e}");
    assert!(parse_response(b"HTTP/1.1 200 OK\r\nContent-").is_err());
}

/// One answer from a local listener, as the server's API would give it.
fn serve_once(response: &'static [u8]) -> (u16, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buf = [0u8; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buf[..n]);
        }
        stream.write_all(response).unwrap();
        // Held open briefly: the answer must be taken as whole from its length, not from a close.
        std::thread::sleep(std::time::Duration::from_millis(300));
        String::from_utf8_lossy(&request).into_owned()
    });
    (port, handle)
}

#[test]
fn test_get_json_asks_for_the_path_and_unwraps_the_answer() {
    let body = br#"{"result":"ok","response":{"list":[{"value":3,"name":"FULL"}]}}"#;
    let mut response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
    response.extend_from_slice(body);
    let (port, handle) = serve_once(Box::leak(response.into_boxed_slice()));
    let started = std::time::Instant::now();
    let v = get_json(port, "/api/list/enums/damage").unwrap();
    assert!(started.elapsed() < std::time::Duration::from_millis(250), "it waited for a close");
    assert_eq!(parse_enum(&v), vec![EnumValue { value: 3, name: "FULL".into() }]);
    let request = handle.join().unwrap();
    assert!(request.starts_with("GET /api/list/enums/damage HTTP/1.0\r\n"), "{request}");
}

#[test]
fn test_a_port_nobody_listens_on_fails_quickly() {
    // Bound and dropped: nothing listens there now.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let started = std::time::Instant::now();
    assert!(http_get(port, "/api/session/status").is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
}
