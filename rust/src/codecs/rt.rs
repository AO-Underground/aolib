//! RT fanta codec: one `animation` in JSON, `<wire>#<variant>` on the wire.
//! Decoding rules live in `spec/packets/CODECS.md`.

use serde_json::{Map, Value};

use crate::error::Error;
use crate::fanta::{escape_fanta, unescape_fanta, FantaCodec};

/// The RT codec instance.
pub struct Rt;

/// The RT codec.
pub static RT: Rt = Rt;

fn is_integer_token(token: &str) -> bool {
    let mut chars = token.chars();
    match chars.next() {
        Some('+' | '-') => {
            let rest: String = chars.collect();
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
        }
        Some(first) => first.is_ascii_digit() && chars.all(|c| c.is_ascii_digit()),
        None => false,
    }
}

fn variant_of(token: Option<&String>) -> i64 {
    token
        .filter(|token| is_integer_token(token))
        .and_then(|token| token.parse().ok())
        .unwrap_or(0)
}

impl FantaCodec for Rt {
    fn encode_fanta(&self, packet: &Map<String, Value>) -> Result<Vec<String>, Error> {
        let animation = packet
            .get("animation")
            .and_then(Value::as_str)
            .unwrap_or("");
        if animation == "custom" {
            let name = packet.get("name").and_then(Value::as_str).unwrap_or("");
            return Ok(vec![escape_fanta(name)]);
        }
        let (wire, variant) = match animation {
            "witness_testimony" => ("testimony1", "0"),
            "end_animation" => ("testimony1", "1"),
            "cross_examination" => ("testimony2", "0"),
            "not_guilty" => ("judgeruling", "0"),
            "guilty" => ("judgeruling", "1"),
            other => return Err(Error::new(format!("RT: unknown animation {other:?}"))),
        };
        Ok(vec![wire.to_string(), variant.to_string()])
    }

    fn decode_fanta(&self, args: &[String]) -> Result<Map<String, Value>, Error> {
        let name = args.first().map(String::as_str).unwrap_or("");
        let variant = variant_of(args.get(1));
        let mut result = Map::new();

        match name {
            "" => return Err(Error::new("RT: empty animation slot")),
            "testimony1" => {
                let animation = if variant == 1 {
                    "end_animation"
                } else {
                    "witness_testimony"
                };
                result.insert(
                    "animation".to_string(),
                    Value::String(animation.to_string()),
                );
            }
            "testimony2" => {
                result.insert(
                    "animation".to_string(),
                    Value::String("cross_examination".to_string()),
                );
            }
            "judgeruling" => {
                let animation = match variant {
                    0 => "not_guilty",
                    1 => "guilty",
                    _ => {
                        return Err(Error::new(format!(
                            "RT: unknown judgeruling variant {:?}",
                            args.get(1)
                        )))
                    }
                };
                result.insert(
                    "animation".to_string(),
                    Value::String(animation.to_string()),
                );
            }
            custom => {
                result.insert("animation".to_string(), Value::String("custom".to_string()));
                result.insert("name".to_string(), Value::String(unescape_fanta(custom)));
            }
        }
        Ok(result)
    }
}
