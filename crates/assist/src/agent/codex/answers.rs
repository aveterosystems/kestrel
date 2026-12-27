//! What Codex asks of our tools, and what it gets back.

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

use crate::{
    Answer, Tools,
    agent::{Heard, use_tool},
};

/// Something it asks that has to be answered.
pub(super) fn asked(method: &str, line: &Value) -> Heard {
    let (id, given) = (line["id"].clone(), line["params"].clone());
    match method {
        "item/tool/call" => Heard::Use(Box::new(
            move |tools| json!({ "id": id, "result": used(tools, &given) }),
        )),
        // It would ask to run or change something, which it has no way to.
        _ => Heard::Reply(json!({ "id": id, "error": { "code": -32601, "message": "There is no such method." } })),
    }
}

fn used(tools: &dyn Tools, given: &Value) -> Value {
    let name = given["tool"].as_str().unwrap_or_default();
    let answer = use_tool(tools, name, &given["arguments"]);
    let is_well = answer.is_ok();
    json!({ "contentItems": written(&answer.unwrap_or_else(Answer::from)), "success": is_well })
}

fn written(answer: &Answer) -> Vec<Value> {
    let text = json!({ "type": "inputText", "text": answer.text });
    let picture = |png: &Vec<u8>| {
        let link = format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png));
        json!({ "type": "inputImage", "imageUrl": link })
    };
    std::iter::once(text)
        .chain(answer.pictures.iter().map(picture))
        .collect()
}
