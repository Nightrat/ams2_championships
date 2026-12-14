//! The optional language models (the race engineer, the story), reached through an
//! OpenAI-compatible API: OpenRouter, or a local server such as Ollama or LM Studio.
//!
//! Plain blocking HTTP(S) through `minreq`, each call with a timeout, made from a thread of its
//! own — never from the spotter's. **The API key is only ever put in the `Authorization`
//! header:** no error this module returns repeats a header, and none quotes the body of a
//! refusal, which a server is free to fill with what it was sent.

use serde::Deserialize;

/// One model an endpoint offers.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelInfo {
    /// The id the endpoint is called with (`vendor/model`, `name:tag`).
    pub id: String,
    /// A readable name, where the endpoint gives one (OpenRouter does; Ollama does not).
    pub name: Option<String>,
    /// What it costs, where the endpoint says (OpenRouter does; a local server does not, and
    /// costs nothing).
    pub pricing: Option<Pricing>,
}

/// US dollars per token.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub prompt: f64,
    pub completion: f64,
}

impl Price {
    pub fn is_free(&self) -> bool {
        self.prompt == 0.0 && self.completion == 0.0
    }
}

/// A model's price: the base one, and the others OpenRouter charges under conditions.
#[derive(Debug, Clone, PartialEq)]
pub struct Pricing {
    pub base: Price,
    pub overrides: Vec<PriceOverride>,
}

/// A price that applies instead of the base one under a condition: at certain hours (which this
/// does not read — they may apply at any time), or from a prompt size on.
#[derive(Debug, Clone, PartialEq)]
pub struct PriceOverride {
    pub price: Price,
    /// Applies only to prompts at least this long.
    pub min_prompt_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct ModelList {
    data: Vec<ModelEntry>,
}

#[derive(Deserialize)]
struct ModelEntry {
    id: String,
    #[serde(default)]
    name: Option<String>,
    /// Read loosely, by hand: a price in an unexpected shape costs that model its price, never
    /// the whole list.
    #[serde(default)]
    pricing: Option<serde_json::Value>,
}

/// The models in a `GET /models` answer: `{"data":[{"id":…,"name":…},…]}`, the shape OpenAI,
/// OpenRouter, Ollama and LM Studio all share. Entries with a blank id are dropped.
pub fn parse_models(body: &[u8]) -> Result<Vec<ModelInfo>, String> {
    let list: ModelList = serde_json::from_slice(body)
        .map_err(|_| "The endpoint's answer is not a list of models.".to_string())?;
    Ok(list
        .data
        .into_iter()
        .filter(|m| !m.id.trim().is_empty())
        .map(|m| ModelInfo {
            id: m.id.trim().to_string(),
            name: m.name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()),
            pricing: m.pricing.as_ref().and_then(parse_pricing),
        })
        .collect())
}

/// A price per token, as OpenRouter writes it (a string, `"0.00000015"`) or as a number.
/// Negative means "not fixed" there (`-1` on its auto-router), so it is no price at all.
fn per_token(v: Option<&serde_json::Value>) -> Option<f64> {
    let n = match v? {
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok()?,
        other => other.as_f64()?,
    };
    (n.is_finite() && n >= 0.0).then_some(n)
}

/// `{"prompt":…,"completion":…,"overrides":[…]}`. No price unless both base figures read; an
/// override missing a figure keeps the base one, and one that will not read is skipped.
fn parse_pricing(v: &serde_json::Value) -> Option<Pricing> {
    let base = Price {
        prompt: per_token(v.get("prompt"))?,
        completion: per_token(v.get("completion"))?,
    };
    let overrides = v
        .get("overrides")
        .and_then(|o| o.as_array())
        .map(|list| {
            list.iter()
                .filter(|o| o.is_object())
                .filter_map(|o| {
                    let prompt = match o.get("prompt") {
                        None => base.prompt,
                        some => per_token(some)?,
                    };
                    let completion = match o.get("completion") {
                        None => base.completion,
                        some => per_token(some)?,
                    };
                    Some(PriceOverride {
                        price: Price { prompt, completion },
                        min_prompt_tokens: o.get("min_prompt_tokens").and_then(|n| n.as_u64()),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Pricing { base, overrides })
}

/// Asks `endpoint` which models it offers. `key` is sent as a bearer token when given.
///
/// The error is a sentence to show as it is.
pub fn list_models(endpoint: &str, key: Option<&str>, timeout_secs: u64) -> Result<Vec<ModelInfo>, String> {
    let mut request = minreq::get(format!("{endpoint}/models")).with_timeout(timeout_secs);
    if let Some(key) = key {
        request = request.with_header("Authorization", format!("Bearer {key}"));
    }
    let response = request
        .send()
        .map_err(|e| format!("Could not reach {endpoint}: {e}"))?;
    match response.status_code {
        200..=299 => parse_models(response.as_bytes()),
        401 | 403 => Err(format!(
            "{endpoint} refused the request ({}): check the API key.",
            response.status_code
        )),
        code => Err(format!("{endpoint} answered {code} {}.", response.reason_phrase)),
    }
}

/// One request to a model: what it is told to be, what it is asked, and how long it may answer.
pub struct Chat<'a> {
    pub endpoint: &'a str,
    pub key: Option<&'a str>,
    pub model: &'a str,
    pub system: &'a str,
    pub user: &'a str,
    pub max_tokens: u32,
    pub timeout_secs: u64,
}

/// Asks the model through `POST {endpoint}/chat/completions` and returns its answer, trimmed.
///
/// The error is a sentence to show as it is. An empty answer is an error too: a model that
/// spent its whole allowance thinking answers with nothing.
pub fn chat(c: &Chat) -> Result<String, String> {
    let body = serde_json::json!({
        "model": c.model,
        "max_tokens": c.max_tokens,
        "messages": [
            { "role": "system", "content": c.system },
            { "role": "user", "content": c.user },
        ],
    });
    let mut request = minreq::post(format!("{}/chat/completions", c.endpoint))
        .with_timeout(c.timeout_secs)
        .with_header("Content-Type", "application/json")
        .with_body(body.to_string());
    if let Some(key) = c.key {
        request = request.with_header("Authorization", format!("Bearer {key}"));
    }
    let response = request
        .send()
        .map_err(|e| format!("Could not reach {}: {e}", c.endpoint))?;
    match response.status_code {
        200..=299 => {}
        401 | 403 => {
            return Err(format!(
                "{} refused the request ({}): check the API key.",
                c.endpoint, response.status_code
            ))
        }
        code => return Err(format!("{} answered {code} {}.", c.endpoint, response.reason_phrase)),
    }
    let answer: serde_json::Value = serde_json::from_slice(response.as_bytes())
        .map_err(|_| "The model's answer could not be read.".to_string())?;
    answer["choices"][0]["message"]["content"]
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "The model answered with nothing.".to_string())
}

#[cfg(test)]
#[path = "tests/llm.rs"]
pub(crate) mod tests;
