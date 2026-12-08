//! Runs the `BitstreamGenerator` conformance scenarios of `test-vectors/link/send/` against
//! `BitstreamGenerator::step` (LNK-003, LNK-021, TV-010…TV-012, TV-023). Every step's outputs
//! must match exactly; an unknown input fails.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test-only harness: malformed vectors must fail loudly (RS-018)"
)]

use ccsds_link::bitstream::{BitstreamGenerator, BitstreamGeneratorConfig};
use ccsds_testkit::{ScenarioFile, VectorFile, hex};
use serde_json::{Map, Value, json};

const FILE: &str = "link/send/bitstream_generator_aos.json";

/// The bit queue of the engine under test, in octets.
const Q: usize = 16;

fn num(v: &Value) -> u64 {
    v.as_u64().unwrap_or_else(|| panic!("{v} is not a number"))
}

fn config(c: &Map<String, Value>) -> BitstreamGeneratorConfig {
    BitstreamGeneratorConfig::new(
        ccsds_core::ids::VcId::<6>::new(u8::try_from(num(&c["vc"])).unwrap()).unwrap(),
        usize::try_from(num(&c["field_len"])).unwrap(),
        hex::decode(c["idle_pattern_hex"].as_str().unwrap()).unwrap()[0],
    )
    .unwrap()
}

#[test]
fn the_bitstream_generator_scenarios_match_exactly() {
    // req: LNK-003, LNK-021, TV-012
    let path = ccsds_testkit::vectors_dir().join(FILE);
    let text = std::fs::read_to_string(&path).unwrap();
    let Ok(VectorFile::EngineScenario(parsed)) = VectorFile::from_json(&text) else {
        panic!("{FILE}: not an engine scenario file");
    };
    let file: ScenarioFile = parsed;
    assert_eq!(file.engine, "bitstream-generator");
    let resolved = file.resolve().unwrap();
    assert!(resolved.len() >= 4);
    let mut failures = Vec::new();
    for scenario in &resolved {
        if scenario.scenario.superseded.is_some() {
            continue;
        }
        let mut engine = BitstreamGenerator::<Q>::new(config(scenario.config));
        let mut area = vec![0xEE_u8; 16];
        for (i, step) in scenario.steps.iter().enumerate() {
            let (key, v) = step.input.iter().next().unwrap();
            let got: Vec<Value> = match key.as_str() {
                "reconfigure" => {
                    let octets = engine.reconfigure(config(v["config"].as_object().unwrap()));
                    if octets > 0 {
                        vec![json!({"notify": {"kind": "Discarded", "octets": octets}})]
                    } else {
                        Vec::new()
                    }
                }
                "submit_bits" => {
                    let bits = hex::decode(v["bits_hex"].as_str().unwrap()).unwrap();
                    let bit_len = usize::try_from(num(&v["bit_len"])).unwrap();
                    match engine.submit_bits(&bits, bit_len) {
                        Ok(()) => Vec::new(),
                        Err(e) => {
                            let mut v = Map::new();
                            v.insert("error".to_owned(), json!(e.kind().name()));
                            if let Some(f) = e.field() {
                                v.insert("field".to_owned(), json!(f.name()));
                            }
                            vec![Value::Object(v)]
                        }
                    }
                }
                "release" => {
                    area.fill(0xEE);
                    match engine.release(area.as_mut_slice()) {
                        Ok(f) => vec![json!({"data_field": {
                            "vc": u8::from(f.vc),
                            "field_hex": hex::encode(f.field.slice(&area).unwrap()),
                            "bdp": f.pointer.to_raw(),
                        }})],
                        Err(e) => {
                            let mut v = Map::new();
                            v.insert("error".to_owned(), json!(e.kind().name()));
                            if let Some(f) = e.field() {
                                v.insert("field".to_owned(), json!(f.name()));
                            }
                            vec![Value::Object(v)]
                        }
                    }
                }
                other => panic!("unknown input {other}"),
            };
            let want: Vec<Value> = step.expect.iter().cloned().map(Value::Object).collect();
            if got != want {
                failures.push(format!(
                    "{} step {i} {}:\n      got  {}\n      want {}",
                    scenario.scenario.id,
                    Value::Object(step.input.clone()),
                    Value::Array(got),
                    Value::Array(want)
                ));
                break;
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
