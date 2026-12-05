//! ARUP fanta codec.
//!
//! `update_data`'s element type depends on the sibling `update_type`:
//! `player_count` carries numbers, everything else strings. The codec maps the
//! string-first `AreaUpdateType` to its legacy integer and back.

use serde_json::{Map, Value};

use crate::error::Error;
use crate::fanta::{escape_fanta, number_token, string_of, unescape_fanta, FantaCodec};
use crate::generated::enums::AreaUpdateType;

/// The ARUP codec instance.
pub struct Arup;

/// The ARUP codec.
pub static ARUP: Arup = Arup;

impl FantaCodec for Arup {
    fn encode_fanta(&self, packet: &Map<String, Value>) -> Result<Vec<String>, Error> {
        let update_type = packet
            .get("update_type")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::new("ARUP: update_type must be a string"))?;
        let update_type: AreaUpdateType = update_type
            .parse()
            .map_err(|err: Error| Error::new(format!("ARUP: {err}")))?;
        let wire = update_type.wire_int();
        let data = packet
            .get("update_data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut args = vec![wire.to_string()];
        for item in &data {
            if wire == AreaUpdateType::PlayerCount.wire_int() {
                args.push(number_token(item));
            } else {
                args.push(escape_fanta(&string_of(item)));
            }
        }
        Ok(args)
    }

    fn decode_fanta(&self, args: &[String]) -> Result<Map<String, Value>, Error> {
        let token = args.first().map(String::as_str).unwrap_or("0");
        let wire = if token.trim().is_empty() {
            0.0
        } else {
            token.trim().parse::<f64>().map_err(|_| {
                Error::new(format!("ARUP: unknown update_type wire value {token:?}"))
            })?
        };
        if !wire.is_finite() || wire.fract() != 0.0 {
            return Err(Error::new(format!(
                "ARUP: unknown update_type wire value {token:?}"
            )));
        }
        let update_type = AreaUpdateType::from_wire_int(wire as i64)
            .ok_or_else(|| Error::new(format!("ARUP: unknown update_type wire value {token:?}")))?;

        let rest = &args[1..];
        let update_data = if wire == AreaUpdateType::PlayerCount.wire_int() as f64 {
            rest.iter()
                .map(|token| {
                    let number = token.trim().parse::<f64>().ok().filter(|n| n.is_finite());
                    match number {
                        Some(n)
                            if n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 =>
                        {
                            Value::from(n as i64)
                        }
                        Some(n) => Value::from(n),
                        None => Value::from(0),
                    }
                })
                .collect::<Vec<_>>()
        } else {
            rest.iter()
                .map(|token| Value::String(unescape_fanta(token)))
                .collect::<Vec<_>>()
        };

        let mut result = Map::new();
        result.insert(
            "update_type".to_string(),
            Value::String(update_type.as_str().to_string()),
        );
        result.insert("update_data".to_string(), Value::Array(update_data));
        Ok(result)
    }
}
