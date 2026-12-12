//! The dedicated server's own HTTP API, as this app uses it: the lists of tracks, cars and
//! setting values a setup is written in, and what the running server is doing.
//!
//! The API answers only on `127.0.0.1` (the app always writes it that way — see
//! [`super::server_setups::build_cfg`]), and only while the server runs. That is why the lists
//! are cached to a file: a setup has to be editable while the server is stopped, and the numeric
//! ids `server.cfg` needs are only ever given out by a running server. They are compiled into the
//! server, so a cached copy stays right until the server is updated, and every start refreshes it.
//!
//! The response shapes are read defensively — every field optional, a list found whether or not
//! it is wrapped — because the API is undocumented beyond its endpoint names and is labelled beta.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The enum lists a setup draws on, by the name the API files them under
/// (`/api/list/enums/<name>`).
pub const ENUMS: [&str; 14] = [
    "damage",
    "damage_scale",
    "random_failures",
    "tire_wear",
    "fuel_usage",
    "penalties",
    "allowed_view",
    "pit_control",
    "weather",
    "livetrack_preset",
    "privatesession",
    "scheduledfcy",
    "online_rep",
    "grid_positions",
];

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Track {
    pub id: i64,
    pub name: String,
    /// How many cars it can start; 0 when the server did not say.
    #[serde(default)]
    pub grid_size: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct VehicleClass {
    pub id: i64,
    /// The name the server matches on.
    pub name: String,
    /// The name to show, where the server gives a friendlier one; else `name`.
    #[serde(default)]
    pub label: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Vehicle {
    pub id: i64,
    pub name: String,
    /// The class it races in, as the server names it.
    #[serde(default)]
    pub class: String,
}

/// One value of an enum or one session flag.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EnumValue {
    pub value: i64,
    pub name: String,
}

/// Everything the running server lists that a setup is written in.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct ServerLists {
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub classes: Vec<VehicleClass>,
    #[serde(default)]
    pub vehicles: Vec<Vehicle>,
    /// Keyed by the names in [`ENUMS`].
    #[serde(default)]
    pub enums: BTreeMap<String, Vec<EnumValue>>,
    #[serde(default)]
    pub flags: Vec<EnumValue>,
    /// When they were fetched (unix seconds).
    #[serde(default)]
    pub fetched_at: u64,
}

impl ServerLists {
    pub fn track(&self, id: i64) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }
    pub fn class(&self, id: i64) -> Option<&VehicleClass> {
        self.classes.iter().find(|c| c.id == id)
    }
    pub fn vehicle(&self, id: i64) -> Option<&Vehicle> {
        self.vehicles.iter().find(|v| v.id == id)
    }
    /// The value of `name` in the enum `list`, matched in any case — the server's names mix
    /// `FULL` and `Any`, and a setup written by hand should not fail on that.
    pub fn enum_value(&self, list: &str, name: &str) -> Option<i64> {
        self.enums
            .get(list)?
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(name))
            .map(|v| v.value)
    }
    pub fn flag_value(&self, name: &str) -> Option<i64> {
        self.flags
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(name))
            .map(|v| v.value)
    }
    /// Whether there is enough here to write a setup the server controls.
    pub fn is_usable(&self) -> bool {
        !self.tracks.is_empty() && !self.flags.is_empty()
    }
}

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct ConnectedPlayer {
    pub name: String,
    pub steam_id: String,
}

/// What the running server reports about itself and its session.
#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct SessionStatus {
    /// The server's own state (`Idle`, `Starting`, `Running`, …), as it spells it.
    pub server_state: String,
    pub connected_to_steam: Option<bool>,
    /// The multiplayer session's state (`Lobby`, `Loading`, `Race`, …) when someone has one open.
    pub session_state: Option<String>,
    /// The stage being raced (`Practice1`, `Qualifying`, `Race1`, …).
    pub session_stage: Option<String>,
    /// The names of the people connected.
    pub players: Vec<String>,
    /// The same people with their Steam IDs, where the server gave one — for the handicaps.
    pub connected: Vec<ConnectedPlayer>,
    /// The session's track, by name where the lists know it.
    pub track: Option<String>,
}

// ── Transport ────────────────────────────────────────────────────────────────────────────────

/// `GET path` on the server's API at `127.0.0.1:port`, answering the body of a `200`.
///
/// HTTP/1.0 and `Connection: close` so the answer ends with the connection; a chunked one is
/// decoded anyway. Short timeouts: this runs on the request path of the app's own status poll,
/// and a server that is still starting must not hold that up.
pub fn http_get(port: u16, path: &str) -> Result<Vec<u8>, String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(400))
        .map_err(|e| format!("the server's HTTP API at port {port} did not answer ({e})"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    stream
        .write_all(
            format!("GET {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if response_complete(&raw) {
                    break;
                }
            }
            // A timeout after a whole answer has arrived is the server keeping the connection
            // open regardless; anything else is a real failure.
            Err(_) if response_complete(&raw) => break,
            Err(e) => return Err(format!("reading from the server's HTTP API failed ({e})")),
        }
    }
    parse_response(&raw)
}

fn header_end(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

fn content_length(head: &str) -> Option<usize> {
    head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case("content-length")
            .then(|| v.trim().parse().ok())
            .flatten()
    })
}

/// Whether `raw` already holds a whole response with a declared length.
fn response_complete(raw: &[u8]) -> bool {
    let Some(end) = header_end(raw) else {
        return false;
    };
    let head = String::from_utf8_lossy(&raw[..end]);
    content_length(&head).is_some_and(|n| raw.len() >= end + n)
}

/// The body of a raw HTTP response, or why there is none. `pub` for the tests.
pub fn parse_response(raw: &[u8]) -> Result<Vec<u8>, String> {
    if raw.is_empty() {
        // What the server does with a request its access rules reject.
        return Err("the server's HTTP API closed the connection without answering — its access \
                    rules refused the request"
            .into());
    }
    let end = header_end(raw).ok_or("the server's HTTP API sent no complete answer")?;
    let head = String::from_utf8_lossy(&raw[..end]);
    let status = head.lines().next().unwrap_or("");
    let code = status.split_whitespace().nth(1).unwrap_or("");
    if code != "200" {
        return Err(format!("the server's HTTP API answered “{}”", status.trim()));
    }
    let body = &raw[end..];
    let chunked = head.lines().any(|l| {
        l.split_once(':').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
        })
    });
    if chunked {
        return dechunk(body);
    }
    Ok(match content_length(&head) {
        Some(n) => body[..n.min(body.len())].to_vec(),
        None => body.to_vec(),
    })
}

fn dechunk(mut body: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let line_end = body
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or("a chunked answer from the server's HTTP API was cut short")?;
        let size_text = String::from_utf8_lossy(&body[..line_end]);
        let size_text = size_text.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| "a chunked answer from the server's HTTP API was malformed")?;
        body = &body[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if body.len() < size {
            return Err("a chunked answer from the server's HTTP API was cut short".into());
        }
        out.extend_from_slice(&body[..size]);
        body = body.get(size + 2..).unwrap_or(&[]);
    }
}

/// `GET path` as JSON, unwrapped from the API's `{"result": "ok", "response": …}` envelope.
pub fn get_json(port: u16, path: &str) -> Result<Value, String> {
    let body = http_get(port, path)?;
    let v: Value = serde_json::from_slice(&body)
        .map_err(|e| format!("the server's HTTP API sent something that is not JSON ({e})"))?;
    unwrap_envelope(v)
}

/// The `response` of the API's envelope, or the error it reports. A body with no envelope at all
/// is taken as it is.
pub fn unwrap_envelope(v: Value) -> Result<Value, String> {
    if let Some(result) = v.get("result").and_then(Value::as_str) {
        if !result.eq_ignore_ascii_case("ok") {
            return Err(format!("the server's HTTP API refused: {result}"));
        }
    }
    Ok(match v {
        Value::Object(mut m) if m.contains_key("response") => m.remove("response").unwrap_or(Value::Null),
        other => other,
    })
}

// ── Lists ────────────────────────────────────────────────────────────────────────────────────

/// The items of a list answer, wherever the server put them: the answer itself, or its `list`.
fn items(v: &Value) -> &[Value] {
    match v {
        Value::Array(a) => a,
        _ => v
            .get("list")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
    }
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

/// An item's id — `id` for tracks and vehicles, `value` for classes and enums. Either is taken
/// wherever it appears.
fn id_of(v: &Value) -> Option<i64> {
    v.get("id")
        .and_then(Value::as_i64)
        .or_else(|| v.get("value").and_then(Value::as_i64))
}

pub fn parse_tracks(v: &Value) -> Vec<Track> {
    items(v)
        .iter()
        .filter_map(|t| {
            Some(Track {
                id: id_of(t)?,
                name: Some(text(t, "name")).filter(|n| !n.is_empty())?,
                grid_size: t
                    .get("gridsize")
                    .or_else(|| t.get("grid_size"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32,
            })
        })
        .collect()
}

pub fn parse_classes(v: &Value) -> Vec<VehicleClass> {
    items(v)
        .iter()
        .filter_map(|c| {
            let name = Some(text(c, "name")).filter(|n| !n.is_empty())?;
            let label = Some(text(c, "translated_name"))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| name.clone());
            Some(VehicleClass {
                id: id_of(c)?,
                name,
                label,
            })
        })
        .collect()
}

pub fn parse_vehicles(v: &Value) -> Vec<Vehicle> {
    items(v)
        .iter()
        .filter_map(|c| {
            Some(Vehicle {
                id: id_of(c)?,
                name: Some(text(c, "name")).filter(|n| !n.is_empty())?,
                class: text(c, "class"),
            })
        })
        .collect()
}

pub fn parse_enum(v: &Value) -> Vec<EnumValue> {
    items(v)
        .iter()
        .filter_map(|e| {
            Some(EnumValue {
                value: id_of(e)?,
                name: Some(text(e, "name")).filter(|n| !n.is_empty())?,
            })
        })
        .collect()
}

/// Every list a setup needs, from the server on `port`. Fails as a whole if any part does: a
/// half set would let a setup be saved that cannot be written.
pub fn fetch_lists(port: u16) -> Result<ServerLists, String> {
    let mut lists = ServerLists {
        tracks: parse_tracks(&get_json(port, "/api/list/tracks")?),
        classes: parse_classes(&get_json(port, "/api/list/vehicle_classes")?),
        vehicles: parse_vehicles(&get_json(port, "/api/list/vehicles")?),
        flags: parse_enum(&get_json(port, "/api/list/flags/session")?),
        fetched_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        ..Default::default()
    };
    for name in ENUMS {
        let values = parse_enum(&get_json(port, &format!("/api/list/enums/{name}"))?);
        lists.enums.insert(name.to_string(), values);
    }
    if !lists.is_usable() {
        return Err("the server's HTTP API answered, but listed no tracks or flags".into());
    }
    Ok(lists)
}

// ── Status ───────────────────────────────────────────────────────────────────────────────────

/// What the server on `port` is doing.
pub fn fetch_status(port: u16, lists: Option<&ServerLists>) -> Result<SessionStatus, String> {
    let v = get_json(port, "/api/session/status?attributes&members")?;
    Ok(parse_status(&v, lists))
}

/// [`fetch_status`]'s reading of an answer.
///
/// A real server answers flat — `{"state", "attributes", "members", "participants", …}` — with
/// `state` the server's own (`Running`) and the session's in `SessionState` / `SessionStage`.
/// An answer nested under `server` / `session` is read too, in case another build splits it.
pub fn parse_status(v: &Value, lists: Option<&ServerLists>) -> SessionStatus {
    let server = v.get("server").filter(|s| s.is_object()).unwrap_or(v);
    let session = v.get("session").filter(|s| s.is_object()).unwrap_or(v);
    let attrs = session.get("attributes").unwrap_or(&Value::Null);
    let word = |key: &str| {
        attrs
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.is_empty() && s != "None")
    };
    let track = attrs.get("TrackId").and_then(Value::as_i64).and_then(|id| {
        lists
            .and_then(|l| l.track(id))
            .map(|t| t.name.clone())
    });
    let members = session
        .get("members")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let players: Vec<String> = members
        .iter()
        .filter_map(|p| Some(text(p, "name")).filter(|n| !n.is_empty()))
        .collect();
    // A Steam ID is 64 bits: the server may send it as a string or a number.
    let connected = members
        .iter()
        .filter_map(|p| {
            let id = match p.get("steamid") {
                Some(Value::String(s)) => s.trim().to_string(),
                Some(Value::Number(n)) => n.to_string(),
                _ => return None,
            };
            Some(ConnectedPlayer {
                name: text(p, "name"),
                steam_id: id,
            })
            .filter(|c| !c.steam_id.is_empty() && c.steam_id.chars().all(|c| c.is_ascii_digit()))
        })
        .collect();
    SessionStatus {
        server_state: text(server, "state"),
        connected_to_steam: server.get("connected_to_steam").and_then(Value::as_bool),
        session_state: word("SessionState"),
        session_stage: word("SessionStage"),
        players,
        connected,
        track,
    }
}

#[cfg(test)]
#[path = "../tests/game/server_api.rs"]
mod tests;
