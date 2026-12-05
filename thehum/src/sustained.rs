use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::{Hash32, Seq, canon, sign};

#[derive(Debug, Clone, PartialEq)]
pub struct Sustained {
    pub tone: Value,
    pub bee: Option<String>,
    pub humd: String,
    pub seq: Seq,
    pub ts_ms: i64,
    pub prev_hash: String,
    pub sig: String,
    written_as: Option<OlderShape>,
}

#[derive(Debug, Clone, PartialEq)]
struct OlderShape {
    tone_under: &'static str,
    humd_under: &'static str,
    beside: Map<String, Value>,
}

impl Sustained {
    pub(crate) fn unsigned(tone: Value, bee: Option<String>, humd: &str, seq: Seq, ts_ms: i64, prev_hash: Hash32) -> Self {
        Self {
            tone,
            bee,
            humd: humd.to_string(),
            seq,
            ts_ms,
            prev_hash: hex::encode(prev_hash),
            sig: String::new(),
            written_as: None,
        }
    }

    pub fn chi(&self) -> &str {
        self.said("chi").unwrap_or("")
    }

    pub fn sid(&self) -> Option<&str> {
        self.said("sid")
    }

    pub fn rid(&self) -> Option<&str> {
        self.said("rid")
    }

    fn said(&self, key: &str) -> Option<&str> {
        self.tone.get(key).and_then(Value::as_str)
    }

    pub fn hash(&self) -> Hash32 {
        sign::hash256(&canon::canonical_bytes_of(self))
    }
}

impl Serialize for Sustained {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (tone_under, humd_under) = self
            .written_as
            .as_ref()
            .map_or(("tone", "humd"), |older| (older.tone_under, older.humd_under));
        let mut line = serializer.serialize_map(None)?;
        line.serialize_entry(humd_under, &self.humd)?;
        line.serialize_entry("seq", &self.seq)?;
        line.serialize_entry("ts_ms", &self.ts_ms)?;
        if let Some(bee) = &self.bee {
            line.serialize_entry("bee", bee)?;
        }
        line.serialize_entry(tone_under, &self.tone)?;
        line.serialize_entry("prev_hash", &self.prev_hash)?;
        line.serialize_entry("sig", &self.sig)?;
        if let Some(older) = &self.written_as {
            for (key, value) in &older.beside {
                line.serialize_entry(key, value)?;
            }
        }
        line.end()
    }
}

impl<'de> Deserialize<'de> for Sustained {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut line = Map::<String, Value>::deserialize(deserializer)?;
        let tone_under = named_now_or_before(&line, "tone", "body");
        let humd_under = named_now_or_before(&line, "humd", "author");
        let tone = taken(&mut line, tone_under)?;
        let humd = typed(taken(&mut line, humd_under)?)?;
        let bee = typed(line.remove("bee").unwrap_or(Value::Null))?;
        let seq = typed(taken(&mut line, "seq")?)?;
        let ts_ms = typed(taken(&mut line, "ts_ms")?)?;
        let prev_hash = typed(taken(&mut line, "prev_hash")?)?;
        let sig = typed(taken(&mut line, "sig")?)?;
        let written_in_the_current_shape = tone_under == "tone" && humd_under == "humd" && line.is_empty();
        let written_as =
            (!written_in_the_current_shape).then_some(OlderShape { tone_under, humd_under, beside: line });
        Ok(Self { tone, bee, humd, seq, ts_ms, prev_hash, sig, written_as })
    }
}

fn named_now_or_before(line: &Map<String, Value>, now: &'static str, before: &'static str) -> &'static str {
    if line.contains_key(now) { now } else { before }
}

fn taken<E: serde::de::Error>(line: &mut Map<String, Value>, key: &'static str) -> Result<Value, E> {
    line.remove(key).ok_or_else(|| E::missing_field(key))
}

fn typed<T: serde::de::DeserializeOwned, E: serde::de::Error>(value: Value) -> Result<T, E> {
    serde_json::from_value(value).map_err(E::custom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_line_in_the_current_shape_reads_back_as_it_was_written() {
        let line = json!({"humd": "humd_a", "seq": 2, "ts_ms": 7, "bee": "bee_b",
                          "tone": {"chi": "prompt", "rid": "r", "sid": "s"}, "prev_hash": "00", "sig": "ff"});
        let sustained: Sustained = serde_json::from_value(line.clone()).unwrap();
        assert_eq!((sustained.chi(), sustained.sid(), sustained.rid()), ("prompt", Some("s"), Some("r")));
        assert_eq!(serde_json::to_value(&sustained).unwrap(), line);
    }

    #[test]
    fn a_line_written_under_the_older_names_is_written_back_under_them() {
        let line = json!({"author": "humd_a", "seq": 2, "ts_ms": 7, "chi": "prompt", "rid": "r",
                          "body": {"chi": "prompt", "rid": "r"}, "prev_hash": "00", "sig": "ff"});
        let sustained: Sustained = serde_json::from_value(line.clone()).unwrap();
        assert_eq!((sustained.humd.as_str(), sustained.chi()), ("humd_a", "prompt"));
        assert_eq!(serde_json::to_value(&sustained).unwrap(), line);
    }
}
