use crate::{Fault, Status};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::sync::LazyLock;

macro_rules! contracts {
    ($($name:ident => $file:literal),+ $(,)?) => {
        $(
            pub(super) static $name: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
                validator(include_str!(concat!("../../../../schemas/engine/v1/", $file, ".schema.json")))
            });
        )+
    };
}

contracts! {
    BUILD => "build-identity",
    CAPABILITIES => "capabilities",
    DAEMON => "daemon-status",
    IPC => "ipc-response",
    REQUEST => "generation-request",
    RESULT => "generation-result",
    ERROR => "structured-error",
}

fn validator(schema: &str) -> jsonschema::Validator {
    jsonschema::draft202012::new(&serde_json::from_str(schema).expect("vendored JSON schema"))
        .expect("valid self-contained Engine schema")
}

pub(super) fn validate(schema: &jsonschema::Validator, value: &Value) -> Result<(), Fault> {
    schema.validate(value).map_err(|error| {
        malformed(format!(
            "Engine contract violation at {}",
            error.instance_path()
        ))
    })
}

pub(super) fn malformed(detail: impl Into<String>) -> Fault {
    Fault::new(Status::MalformedOutput, detail)
}

pub(super) fn document(bytes: &[u8]) -> Result<Value, Fault> {
    if bytes.is_empty() {
        return Err(Fault::new(
            Status::MissingOutput,
            "Engine returned no machine document",
        ));
    }
    if !bytes.ends_with(b"\n") {
        return Err(malformed("Engine machine document lacks a trailing LF"));
    }
    let value = parse_unique_json(bytes)
        .map_err(|error| malformed(format!("invalid Engine machine JSON: {error}")))?;
    if !value.is_object() {
        return Err(malformed("Engine machine document must be a JSON object"));
    }
    Ok(value)
}

/// Decode JSON while rejecting duplicate object members at any depth.
pub fn parse_unique_json(bytes: &[u8]) -> serde_json::Result<Value> {
    serde_json::from_slice(bytes).map(|StrictValue(value)| value)
}

struct StrictValue(Value);

impl<'de> Deserialize<'de> for StrictValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(UniqueMembers).map(Self)
    }
}

struct UniqueMembers;

impl<'de> Visitor<'de> for UniqueMembers {
    type Value = Value;

    fn expecting(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("JSON without duplicate object members")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut object = Map::new();
        while let Some((key, StrictValue(value))) = map.next_entry()? {
            if object.insert(key, value).is_some() {
                return Err(de::Error::custom("duplicate object member"));
            }
        }
        Ok(Value::Object(object))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut values = Vec::new();
        while let Some(StrictValue(value)) = seq.next_element()? {
            values.push(value);
        }
        Ok(Value::Array(values))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Value, E> {
        Ok(Value::from(value))
    }
    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Value, E> {
        Ok(Value::from(value))
    }
    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Value, E> {
        Ok(Value::from(value))
    }
    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Value, E> {
        Ok(Value::from(value))
    }
    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> {
        Ok(Value::from(value))
    }
    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    #[test]
    fn published_engine_contract_fixtures() {
        let schemas = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/engine");
        for revision in ["v1", "v2"] {
            let root = schemas.join(revision);
            let manifest = fs::read_to_string(root.join("SHA256SUMS")).unwrap();
            for line in manifest.lines() {
                let (digest, path) = line.split_once("  ").unwrap();
                assert_eq!(
                    super::super::hex_digest(&fs::read(root.join(path)).unwrap()),
                    digest,
                    "{revision} {path}"
                );
            }
        }
        let root = schemas.join("v1");
        let mut files = 0;
        for entry in fs::read_dir(root.join("fixtures")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            files += 1;
            let name = path.file_stem().unwrap().to_str().unwrap();
            let schema =
                validator(&fs::read_to_string(root.join(format!("{name}.schema.json"))).unwrap());
            let cases: Vec<Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert!(!cases.is_empty());
            for case in cases {
                assert_eq!(
                    schema.is_valid(&case["instance"]),
                    case["valid"].as_bool().unwrap(),
                    "{name} {}",
                    case["label"]
                );
                if name == "evidence-bundle" && case["label"] == "external-measurements" {
                    let output = &case["instance"]["outputs"][0];
                    let bytes = fs::read(root.join("fixtures/evidence/outputs/notes.txt")).unwrap();
                    assert_eq!(output["path"], "outputs/notes.txt");
                    assert_eq!(output["artifact"]["size_bytes"], bytes.len());
                    assert_eq!(
                        output["artifact"]["sha256"],
                        super::super::hex_digest(&bytes)
                    );
                }
            }
        }
        assert_eq!(files, 21);
    }

    #[test]
    fn g7a_reply_extensions_validate_alongside_older_replies() {
        let cases = |source| serde_json::from_str::<Vec<Value>>(source).unwrap();
        let mut capabilities = cases(include_str!(
            "../../../../schemas/engine/v1/fixtures/capabilities.json"
        ))[0]["instance"]
            .clone();
        assert!(CAPABILITIES.is_valid(&capabilities));
        capabilities["models"][0]["admissible_max_square"] = serde_json::json!(0);
        assert!(CAPABILITIES.is_valid(&capabilities));
        capabilities["models"][0]["admissible_max_square"] = serde_json::json!(-1);
        assert!(!CAPABILITIES.is_valid(&capabilities));

        let mut status = cases(include_str!(
            "../../../../schemas/engine/v1/fixtures/daemon-status.json"
        ))[0]["instance"]
            .clone();
        assert!(DAEMON.is_valid(&status));
        status["measurement_lease"] = serde_json::json!({
            "holder":"benchmark-test", "acquired_unix_ms":1, "expires_unix_ms":1001,
        });
        assert!(DAEMON.is_valid(&status));
        status["measurement_lease"]["holder"] = serde_json::json!("");
        assert!(!DAEMON.is_valid(&status));
    }

    #[test]
    fn rejects_duplicate_members_at_any_depth() {
        assert!(document(b"{\"a\":[{\"b\":null,\"b\":7}]}\n").is_err());
    }
}
