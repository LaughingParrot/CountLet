//! The Model Context Protocol, as far as CountLet needs it: an AI app sends one JSON message per line,
//! and may list and call tools that only read.

use serde_json::{json, Map, Value};

/// The newest first.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// No honest message comes near this size.
pub const LONGEST_LINE: usize = 1 << 20;

const NOT_JSON: i32 = -32700;
const NOT_A_REQUEST: i32 = -32600;
const NO_SUCH_METHOD: i32 = -32601;
const WRONG_VALUES: i32 = -32602;

pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// The JSON schema of what it takes.
    pub takes: Value,
}

pub struct Server {
    pub version: &'static str,
    /// What the AI should know before it uses the tools.
    pub about: &'static str,
    pub tools: Vec<Tool>,
}

/// The answer of a tool, or in plain words why there is none.
pub type Said = Result<Value, String>;

impl Server {
    /// The answer to one line, if it needs one. `call` gets the name and the values for a tool.
    pub fn answer(&self, line: &[u8], call: &mut dyn FnMut(&str, &Map<String, Value>) -> Said) -> Option<String> {
        if line.iter().all(u8::is_ascii_whitespace) {
            return None;
        }
        if line.len() > LONGEST_LINE {
            return Some(fault(&Value::Null, NOT_A_REQUEST, "The message is too long").to_string());
        }
        let answer = match serde_json::from_slice(line) {
            Err(_) => Some(fault(&Value::Null, NOT_JSON, "This is not JSON")),
            Ok(Value::Array(all)) if !all.is_empty() => {
                let answers: Vec<_> = all.iter().filter_map(|one| self.one(one, call)).collect();
                (!answers.is_empty()).then_some(Value::Array(answers))
            }
            Ok(one) => self.one(&one, call),
        };
        answer.map(|a| a.to_string())
    }

    fn one(&self, message: &Value, call: &mut dyn FnMut(&str, &Map<String, Value>) -> Said) -> Option<Value> {
        let id = message.get("id").filter(|id| id.is_string() || id.is_number());
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            // An answer to a question that was never asked needs no answer.
            let is_answer = message.get("result").is_some() || message.get("error").is_some();
            return (!is_answer).then(|| fault(id.unwrap_or(&Value::Null), NOT_A_REQUEST, "This is not a request"));
        };
        // Without an id it only tells something.
        let id = id?;
        let nothing = Map::new();
        let given = message.get("params").and_then(Value::as_object).unwrap_or(&nothing);
        let result = match method {
            "initialize" => self.hello(given),
            "ping" => json!({}),
            "tools/list" => json!({ "tools": self.tools.iter().map(Tool::card).collect::<Vec<_>>() }),
            "tools/call" => {
                let name = given.get("name").and_then(Value::as_str).unwrap_or_default();
                if !self.tools.iter().any(|t| t.name == name) {
                    return Some(fault(id, WRONG_VALUES, "There is no such tool"));
                }
                let values = match given.get("arguments") {
                    None | Some(Value::Null) => &nothing,
                    Some(Value::Object(values)) => values,
                    Some(_) => return Some(fault(id, WRONG_VALUES, "The arguments must be an object")),
                };
                let (text, failed) = match call(name, values) {
                    Ok(v) => (v.to_string(), false),
                    Err(why) => (why, true),
                };
                json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
            }
            _ => return Some(fault(id, NO_SUCH_METHOD, "CountLet does not offer this")),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    fn hello(&self, given: &Map<String, Value>) -> Value {
        let wanted = given.get("protocolVersion").and_then(Value::as_str);
        let version = VERSIONS.into_iter().find(|v| Some(*v) == wanted).unwrap_or(VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "countlet", "title": "CountLet", "version": self.version },
            "instructions": self.about,
        })
    }
}

impl Tool {
    fn card(&self) -> Value {
        json!({
            "name": self.name,
            "title": self.title,
            "description": self.about,
            "inputSchema": self.takes,
            "annotations": { "title": self.title, "readOnlyHint": true, "openWorldHint": false },
        })
    }
}

fn fault(id: &Value, code: i32, why: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": why } })
}

/// The entry that AI apps with a settings file want for CountLet.
pub fn setup(exe: &str) -> String {
    let entry = json!({ "mcpServers": { "countlet": { "command": exe, "args": ["--mcp"] } } });
    serde_json::to_string_pretty(&entry).unwrap_or_default()
}

/// Year, month and day of a date such as "2026-12-23".
pub fn date(text: &str) -> Option<(u16, u16, u16)> {
    let shape = text.len() == 10 && text.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    if !shape {
        return None;
    }
    let (y, m, d): (u16, u16, u16) = (text[..4].parse().ok()?, text[5..7].parse().ok()?, text[8..].parse().ok()?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        2 => 28 + u16::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    ((1970..3000).contains(&y) && (1..=days).contains(&d)).then_some((y, m, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> Server {
        let takes = json!({ "type": "object" });
        Server { version: "1", about: "Read only.", tools: vec![Tool { name: "look", title: "Look", about: "Looks.", takes }] }
    }

    fn ask(line: &str) -> Option<Value> {
        let mut call = |name: &str, values: &Map<String, Value>| match values.get("fail") {
            Some(_) => Err("No data".to_owned()),
            None => Ok(json!({ "tool": name, "n": values.len() })),
        };
        server().answer(line.as_bytes(), &mut call).map(|a| {
            assert!(!a.contains('\n'), "one line each");
            serde_json::from_str(&a).unwrap()
        })
    }

    fn code(line: &str) -> i64 {
        ask(line).unwrap()["error"]["code"].as_i64().unwrap()
    }

    #[test]
    fn the_first_words() {
        let hello = |v: &str| {
            let line = format!(r#"{{"jsonrpc":"2.0","id":0,"method":"initialize","params":{{"protocolVersion":"{v}"}}}}"#);
            ask(&line).unwrap()["result"].clone()
        };
        assert_eq!(hello("2025-06-18")["protocolVersion"], "2025-06-18");
        assert_eq!(hello("1999-01-01")["protocolVersion"], "2025-11-25", "the newest one known");
        let h = hello("2025-11-25");
        assert_eq!((&h["serverInfo"]["name"], &h["instructions"]), (&json!("countlet"), &json!("Read only.")));
        assert_eq!(h["capabilities"], json!({ "tools": {} }));
        assert_eq!(ask(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#), None);
        assert_eq!(ask(r#"{"jsonrpc":"2.0","id":"a","method":"ping"}"#).unwrap(), json!({"jsonrpc":"2.0","id":"a","result":{}}));
    }

    #[test]
    fn tools_are_listed_and_called() {
        let list = ask(r#"{"id":1,"method":"tools/list"}"#).unwrap();
        let card = &list["result"]["tools"][0];
        assert_eq!((&card["name"], &card["annotations"]["readOnlyHint"]), (&json!("look"), &json!(true)));
        assert_eq!(card["inputSchema"]["type"], "object");
        let call = |rest: &str| ask(&format!(r#"{{"id":2,"method":"tools/call","params":{{"name":"look"{rest}}}}}"#)).unwrap();
        let done = call(r#","arguments":{"a":1}"#);
        assert_eq!(done["result"]["isError"], false);
        assert_eq!(done["result"]["content"][0]["text"], r#"{"n":1,"tool":"look"}"#);
        assert_eq!(call("")["result"]["content"][0]["text"], r#"{"n":0,"tool":"look"}"#);
        let failed = call(r#","arguments":{"fail":1}"#);
        assert_eq!((&failed["result"]["isError"], &failed["result"]["content"][0]["text"]), (&json!(true), &json!("No data")));
        assert_eq!(call(r#","arguments":[1]"#)["error"]["code"], WRONG_VALUES);
        assert_eq!(code(r#"{"id":3,"method":"tools/call","params":{"name":"delete"}}"#), i64::from(WRONG_VALUES));
    }

    #[test]
    fn nonsense_gets_a_fault_and_never_stops_it() {
        assert_eq!(code("{"), i64::from(NOT_JSON));
        assert_eq!(code("\u{1}\u{2}"), i64::from(NOT_JSON));
        assert_eq!(code("[]"), i64::from(NOT_A_REQUEST));
        assert_eq!(code("7"), i64::from(NOT_A_REQUEST));
        assert_eq!(code(r#"{"id":1}"#), i64::from(NOT_A_REQUEST));
        assert_eq!(code(r#"{"id":1,"method":"resources/list"}"#), i64::from(NO_SUCH_METHOD));
        assert_eq!(code(&"[".repeat(5000)), i64::from(NOT_JSON), "deep nesting");
        assert_eq!(code(&" 1".repeat(LONGEST_LINE)), i64::from(NOT_A_REQUEST));
        for quiet in ["", "  \r", r#"{"id":1,"result":{}}"#, r#"{"method":"nothing/known"}"#, r#"{"id":null,"method":"ping"}"#] {
            assert_eq!(ask(quiet), None, "{quiet}");
        }
        let both = ask(r#"[{"id":1,"method":"ping"},{"method":"x"},{"id":2,"method":"y"}]"#).unwrap();
        assert_eq!(both.as_array().unwrap().len(), 2);
    }

    #[test]
    fn dates() {
        assert_eq!(date("2026-12-23"), Some((2026, 12, 23)));
        assert_eq!(date("2028-02-29"), Some((2028, 2, 29)));
        for bad in ["", "2026-1-1", "2026-13-01", "2026-02-29", "2026-00-10", "2026-04-31", "2026-01-00", "0001-01-01", "23.12.2026", "２０２６", "2026-12-23T1"] {
            assert_eq!(date(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_setup_can_be_pasted() {
        let v: Value = serde_json::from_str(&setup(r"C:\My Apps\CountLet.exe")).unwrap();
        assert_eq!(v["mcpServers"]["countlet"], json!({ "command": r"C:\My Apps\CountLet.exe", "args": ["--mcp"] }));
    }
}
