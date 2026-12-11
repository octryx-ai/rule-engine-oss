#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, BufWriter, Write};

use canonical_rule_engine::{
    CORE_RELEASE_ID, CompiledList, CompiledLists, ENGINE_CONTRACT_VERSION, ENGINE_ID, Engine,
    Limits, ListLimits, ListMatchMode, RuleSet, SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};

const PROTOCOL_VERSION: u16 = 1;
const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
const MAX_GENERATIONS: usize = 128;

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Handshake {
        protocol_version: u16,
    },
    Compile {
        protocol_version: u16,
        handle: String,
        rule_set: RuleSet,
        lists: Vec<ListFixture>,
    },
    Evaluate {
        protocol_version: u16,
        handle: String,
        transaction: Vec<TransactionEntry>,
    },
    Release {
        protocol_version: u16,
        handle: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TransactionEntry {
    variable: String,
    value: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListFixture {
    id: u64,
    #[serde(default)]
    match_mode: ListMatchMode,
    values: Vec<String>,
}

struct Generation {
    engine: Engine,
    lists: CompiledLists,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Response<T: Serialize> {
    Ok { value: T },
    Error { error: ErrorBody },
}

#[derive(Serialize)]
struct ErrorBody {
    phase: &'static str,
    code: String,
    path: Option<String>,
    message: String,
}

fn main() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut input = BufReader::new(stdin.lock());
    let mut output = BufWriter::new(stdout.lock());
    let mut generations = HashMap::<String, Generation>::new();

    while let Some(frame) = read_bounded_line(&mut input)? {
        let response = match frame {
            Ok(bytes) => handle(&bytes, &mut generations),
            Err(()) => Response::Error {
                error: ErrorBody {
                    phase: "wire",
                    code: "frame_too_large".to_owned(),
                    path: None,
                    message: format!("frame exceeds {MAX_FRAME_BYTES} bytes"),
                },
            },
        };
        serde_json::to_writer(&mut output, &response)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
}

fn handle(
    bytes: &[u8],
    generations: &mut HashMap<String, Generation>,
) -> Response<serde_json::Value> {
    let request: Request = match serde_json::from_slice(bytes) {
        Ok(request) => request,
        Err(error) => return response_error("wire", "invalid_json", None, error.to_string()),
    };
    let version = match &request {
        Request::Handshake { protocol_version }
        | Request::Compile {
            protocol_version, ..
        }
        | Request::Evaluate {
            protocol_version, ..
        }
        | Request::Release {
            protocol_version, ..
        } => *protocol_version,
    };
    if version != PROTOCOL_VERSION {
        return response_error(
            "wire",
            "unsupported_protocol_version",
            Some("protocol_version".to_owned()),
            format!("protocol version {version} is unsupported; expected {PROTOCOL_VERSION}"),
        );
    }

    match request {
        Request::Handshake { .. } => Response::Ok {
            value: serde_json::json!({
                "protocol_version": PROTOCOL_VERSION,
                "engine_id": ENGINE_ID,
                "engine_contract_version": ENGINE_CONTRACT_VERSION,
                "rule_schema_version": SCHEMA_VERSION,
                "core_release_id": CORE_RELEASE_ID,
            }),
        },
        Request::Compile {
            handle,
            rule_set,
            lists,
            ..
        } => compile(handle, rule_set, lists, generations),
        Request::Evaluate {
            handle,
            transaction,
            ..
        } => evaluate(&handle, transaction, generations),
        Request::Release { handle, .. } => {
            generations.remove(&handle);
            Response::Ok {
                value: serde_json::Value::Null,
            }
        }
    }
}

fn compile(
    handle: String,
    rule_set: RuleSet,
    lists: Vec<ListFixture>,
    generations: &mut HashMap<String, Generation>,
) -> Response<serde_json::Value> {
    if handle.is_empty() || handle.len() > 128 {
        return response_error(
            "wire",
            "invalid_handle",
            Some("handle".to_owned()),
            "handle is empty or too long",
        );
    }
    if !generations.contains_key(&handle) && generations.len() >= MAX_GENERATIONS {
        return response_error(
            "compile",
            "generation_limit_exceeded",
            Some("handle".to_owned()),
            format!("runner already holds the maximum {MAX_GENERATIONS} generations"),
        );
    }
    let engine = match Engine::new(rule_set, Limits::default()) {
        Ok(engine) => engine,
        Err(build) => {
            return response_error(
                "compile",
                &format!("{:?}", build.kind()).to_lowercase(),
                Some(build.path().to_owned()),
                build.message(),
            );
        }
    };
    let mut materialized = CompiledLists::new();
    for (index, list) in lists.into_iter().enumerate() {
        let compiled =
            match CompiledList::compile(list.match_mode, list.values, ListLimits::default()) {
                Ok(compiled) => compiled,
                Err(build) => {
                    return response_error(
                        "compile",
                        &format!("{:?}", build.kind()).to_lowercase(),
                        Some(format!("lists[{index}].{}", build.path())),
                        build.message(),
                    );
                }
            };
        if materialized.insert(list.id, compiled).is_some() {
            return response_error(
                "compile",
                "duplicate_list",
                Some("lists".to_owned()),
                format!("list {} is repeated", list.id),
            );
        }
    }
    generations.insert(
        handle,
        Generation {
            engine,
            lists: materialized,
        },
    );
    Response::Ok {
        value: serde_json::json!({"protocol_version": PROTOCOL_VERSION}),
    }
}

fn evaluate(
    handle: &str,
    entries: Vec<TransactionEntry>,
    generations: &HashMap<String, Generation>,
) -> Response<serde_json::Value> {
    let Some(generation) = generations.get(handle) else {
        return response_error(
            "evaluate",
            "unknown_handle",
            Some("handle".to_owned()),
            "compiled handle is unknown",
        );
    };
    let transaction = match generation.engine.transaction(
        entries
            .into_iter()
            .map(|entry| (entry.variable, entry.value))
            .collect(),
    ) {
        Ok(transaction) => transaction,
        Err(error) => {
            return response_error("transaction", "invalid_transaction", None, error.message());
        }
    };
    match generation.engine.evaluate(&transaction, &generation.lists) {
        Ok(outcome) => serialize_outcome(outcome),
        Err(error_value) => {
            let code = match error_value {
                canonical_rule_engine::EvaluationError::TransactionExceedsEngineLimits => {
                    "transaction_exceeds_engine_limits"
                }
                canonical_rule_engine::EvaluationError::MissingList { .. } => "missing_list",
                canonical_rule_engine::EvaluationError::ScoreOverflow { .. } => "score_overflow",
            };
            response_error("evaluate", code, None, error_value.to_string())
        }
    }
}

fn serialize_outcome(outcome: impl Serialize) -> Response<serde_json::Value> {
    match serde_json::to_value(outcome) {
        Ok(value) => Response::Ok { value },
        Err(error) => response_error(
            "wire",
            "outcome_serialization_failed",
            None,
            error.to_string(),
        ),
    }
}

fn response_error(
    phase: &'static str,
    code: &str,
    path: Option<String>,
    message: impl Into<String>,
) -> Response<serde_json::Value> {
    Response::Error {
        error: ErrorBody {
            phase,
            code: code.to_owned(),
            path,
            message: message.into(),
        },
    }
}

fn read_bounded_line(reader: &mut impl BufRead) -> io::Result<Option<Result<Vec<u8>, ()>>> {
    let mut line = Vec::new();
    let mut exceeded = false;
    let mut saw_data = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return if saw_data {
                Ok(Some(if exceeded { Err(()) } else { Ok(line) }))
            } else {
                Ok(None)
            };
        }
        saw_data = true;
        let newline = available.iter().position(|byte| *byte == b'\n');
        let consumed = newline.map_or(available.len(), |index| index + 1);
        let payload = newline.map_or(available, |index| &available[..index]);
        if !exceeded {
            if line.len().saturating_add(payload.len()) > MAX_FRAME_BYTES {
                exceeded = true;
                line.clear();
            } else {
                line.extend_from_slice(payload);
            }
        }
        reader.consume(consumed);
        if newline.is_some() {
            return Ok(Some(if exceeded { Err(()) } else { Ok(line) }));
        }
    }
}

#[cfg(test)]
mod tests;
