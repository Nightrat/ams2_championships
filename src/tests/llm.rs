use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;

/// A stand-in endpoint on loopback that answers one request with `status` and `body`. The
/// handle gives back the request it was sent, headers and body.
pub(crate) fn stand_in(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
    let (url, handle) = stand_in_for(status, body, 1);
    (url, std::thread::spawn(move || handle.join().unwrap().remove(0)))
}

/// [`stand_in`] for `count` requests in a row, each answered the same.
pub(crate) fn stand_in_for(
    status: &str,
    body: &str,
    count: usize,
) -> (String, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}/v1", listener.local_addr().unwrap().port());
    let (status, body) = (status.to_string(), body.to_string());
    let handle = std::thread::spawn(move || {
        (0..count)
            .map(|_| {
                let (mut conn, _) = listener.accept().unwrap();
                let request = read_request(&mut conn);
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                conn.write_all(response.as_bytes()).unwrap();
                request
            })
            .collect()
    });
    (url, handle)
}

/// One request off the connection: the headers, then as much body as they announce.
fn read_request(conn: &mut std::net::TcpStream) -> String {
    let mut request = Vec::new();
    let mut buf = [0u8; 4096];
    let header_end = loop {
        if let Some(i) = request.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let n = conn.read(&mut buf).unwrap();
        if n == 0 {
            return String::from_utf8_lossy(&request).into_owned();
        }
        request.extend_from_slice(&buf[..n]);
    };
    let length = String::from_utf8_lossy(&request[..header_end])
        .lines()
        .find_map(|l| {
            let (name, value) = l.split_once(':')?;
            name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    while request.len() < header_end + length {
        let n = conn.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        request.extend_from_slice(&buf[..n]);
    }
    String::from_utf8_lossy(&request).into_owned()
}

/// An address nothing is listening on.
fn closed_endpoint() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    format!("http://127.0.0.1:{port}/v1")
}

const OPENROUTER_LIKE: &str = r#"{"data":[
    {"id":"vendor/fast","name":"Vendor: Fast","pricing":{"prompt":"0"}},
    {"id":"other/big","name":"  ","context_length":128000}
]}"#;

const OLLAMA_LIKE: &str = r#"{"object":"list","data":[
    {"id":"llama3.1:8b","object":"model","owned_by":"library"},
    {"id":"   ","object":"model"}
]}"#;

#[test]
fn test_models_are_read_from_openrouter_and_ollama_shaped_answers() {
    assert_eq!(
        parse_models(OPENROUTER_LIKE.as_bytes()).unwrap(),
        vec![
            ModelInfo { id: "vendor/fast".into(), name: Some("Vendor: Fast".into()), pricing: None },
            ModelInfo { id: "other/big".into(), name: None, pricing: None },
        ]
    );
    assert_eq!(
        parse_models(OLLAMA_LIKE.as_bytes()).unwrap(),
        vec![ModelInfo { id: "llama3.1:8b".into(), name: None, pricing: None }],
        "a blank id is dropped"
    );
}

fn pricing_of(json: &str) -> Option<Pricing> {
    let body = format!(r#"{{"data":[{{"id":"m","pricing":{json}}}]}}"#);
    parse_models(body.as_bytes()).unwrap().remove(0).pricing
}

#[test]
fn test_prices_are_read_as_openrouter_writes_them() {
    // Strings, dollars per token; the fields this does not use are ignored.
    let p = pricing_of(r#"{"prompt":"0.00000015","completion":"0.0000006","web_search":"0.01"}"#)
        .unwrap();
    assert_eq!(p.base, Price { prompt: 0.000_000_15, completion: 0.000_000_6 });
    assert!(p.overrides.is_empty());
    assert!(!p.base.is_free());
    // Numbers read too, and zero is free.
    assert!(pricing_of(r#"{"prompt":0,"completion":0}"#).unwrap().base.is_free());
}

#[test]
fn test_overrides_keep_the_base_figure_they_leave_out_and_their_prompt_size() {
    let p = pricing_of(
        r#"{"prompt":"0.000001","completion":"0.000002","overrides":[
            {"utc_days":"monday","utc_start":100,"utc_end":400,"prompt":"0.000003"},
            {"min_prompt_tokens":272000,"prompt":"0.000004","completion":"0.000008"},
            {"prompt":"not a number"},
            "nonsense"
        ]}"#,
    )
    .unwrap();
    assert_eq!(
        p.overrides,
        vec![
            PriceOverride {
                price: Price { prompt: 0.000_003, completion: 0.000_002 },
                min_prompt_tokens: None,
            },
            PriceOverride {
                price: Price { prompt: 0.000_004, completion: 0.000_008 },
                min_prompt_tokens: Some(272_000),
            },
        ],
        "an override that will not read is skipped, not the price"
    );
}

#[test]
fn test_a_price_that_is_missing_or_not_fixed_is_no_price_and_keeps_the_model() {
    assert_eq!(pricing_of(r#"{"prompt":"0.000001"}"#), None, "no completion price");
    assert_eq!(pricing_of(r#"{"prompt":"-1","completion":"-1"}"#), None, "OpenRouter's 'not fixed'");
    assert_eq!(pricing_of(r#""cheap""#), None);
    assert_eq!(pricing_of(r#"{"prompt":[1],"completion":"0"}"#), None);
}

#[test]
fn test_an_answer_that_is_not_a_model_list_is_an_error() {
    assert!(parse_models(b"<html>Not found</html>").is_err());
    assert!(parse_models(br#"{"models":[]}"#).is_err());
}

#[test]
fn test_listing_asks_for_models_with_the_key_as_a_bearer_token() {
    let (url, seen) = stand_in("200 OK", OLLAMA_LIKE);
    let models = list_models(&url, Some("sk-or-bearer"), 5).unwrap();
    assert_eq!(models.len(), 1);
    let request = seen.join().unwrap();
    assert!(request.starts_with("GET /v1/models "), "{request}");
    assert!(request.contains("Authorization: Bearer sk-or-bearer\r\n"), "{request}");
}

#[test]
fn test_listing_without_a_key_sends_no_authorization() {
    let (url, seen) = stand_in("200 OK", OLLAMA_LIKE);
    list_models(&url, None, 5).unwrap();
    let request = seen.join().unwrap();
    assert!(!request.to_ascii_lowercase().contains("authorization"), "{request}");
}

#[test]
fn test_a_refused_key_says_so_without_quoting_what_the_server_said() {
    // A server is free to echo what it was sent into its refusal.
    let (url, seen) = stand_in("401 Unauthorized", r#"{"error":"bad key sk-or-echoed"}"#);
    let err = list_models(&url, Some("sk-or-echoed"), 5).unwrap_err();
    seen.join().unwrap();
    assert!(err.contains("API key"), "{err}");
    assert!(!err.contains("sk-or-echoed"), "{err}");
}

#[test]
fn test_another_failure_names_the_status() {
    let (url, seen) = stand_in("503 Service Unavailable", "{}");
    let err = list_models(&url, None, 5).unwrap_err();
    seen.join().unwrap();
    assert!(err.contains("503"), "{err}");
}

#[test]
fn test_an_endpoint_nobody_answers_at_is_an_error_not_a_hang() {
    let err = list_models(&closed_endpoint(), None, 2).unwrap_err();
    assert!(err.starts_with("Could not reach"), "{err}");
}

fn chat_to(endpoint: &str, key: Option<&str>) -> Result<String, String> {
    chat(&Chat {
        endpoint,
        key,
        model: "vendor/writer",
        system: "You write race reports.",
        user: r#"{"round":3}"#,
        max_tokens: 300,
        timeout_secs: 5,
    })
}

#[test]
fn test_a_chat_sends_the_model_both_messages_and_the_key_and_returns_the_answer() {
    let (url, seen) = stand_in(
        "200 OK",
        r#"{"choices":[{"message":{"role":"assistant","content":"  Senna won at Imola.\n"}}]}"#,
    );
    assert_eq!(chat_to(&url, Some("sk-or-chat")).unwrap(), "Senna won at Imola.");
    let request = seen.join().unwrap();
    assert!(request.starts_with("POST /v1/chat/completions "), "{request}");
    assert!(request.contains("Authorization: Bearer sk-or-chat\r\n"), "{request}");
    let body: serde_json::Value =
        serde_json::from_str(&request[request.find("\r\n\r\n").unwrap() + 4..]).unwrap();
    assert_eq!(body["model"], "vendor/writer");
    assert_eq!(body["max_tokens"], 300);
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][0]["content"], "You write race reports.");
    assert_eq!(body["messages"][1]["role"], "user");
    assert_eq!(body["messages"][1]["content"], r#"{"round":3}"#);
}

#[test]
fn test_an_empty_or_unreadable_answer_is_an_error() {
    let (url, seen) = stand_in("200 OK", r#"{"choices":[{"message":{"content":null}}]}"#);
    assert_eq!(chat_to(&url, None).unwrap_err(), "The model answered with nothing.");
    seen.join().unwrap();
    let (url, seen) = stand_in("200 OK", "not json");
    assert!(chat_to(&url, None).is_err());
    seen.join().unwrap();
}

#[test]
fn test_a_refused_chat_says_so_without_quoting_the_server() {
    let (url, seen) = stand_in("401 Unauthorized", r#"{"error":"bad key sk-or-chat-echo"}"#);
    let err = chat_to(&url, Some("sk-or-chat-echo")).unwrap_err();
    seen.join().unwrap();
    assert!(err.contains("API key") && !err.contains("sk-or-chat-echo"), "{err}");
}
