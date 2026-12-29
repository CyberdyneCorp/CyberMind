//! The assistant against a pretended API: nothing leaves the computer.

use anthropic::transport::mock::MockHttpClient;
use anthropic::types::beta::messages::BetaMessage;
use anyhow::{Result, bail};
use cybermind_agent::{Agent, Conversation, Event, Model, Question};
use futures::StreamExt;
use futures::channel::mpsc;
use serde_json::{Value, json};

fn reply(stop: &str, content: Value) -> BetaMessage {
    let message = json!({
        "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-5-6",
        "content": content, "stop_reason": stop, "stop_sequence": null,
        "usage": { "input_tokens": 1, "output_tokens": 1 },
    });
    serde_json::from_value(message).unwrap()
}

fn call(id: &str, name: &str, input: Value) -> Value {
    json!({ "type": "tool_use", "id": id, "name": name, "input": input })
}

fn text(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

fn question(text: &str) -> Question {
    Question {
        text: text.into(),
        situation: "Sheet 1 is open.".into(),
        pdf: None,
    }
}

/// Asks, and answers tool calls with `tool`. Returns the text and the calls.
async fn ask(
    api: &MockHttpClient,
    model: &str,
    conversation: &Conversation,
    text: &str,
    tool: impl Fn(&str, &Value) -> Result<String>,
) -> (Result<()>, String, Vec<String>) {
    let agent = Agent::with_client(api.client(), Model::by_id(model));
    let (sender, mut events) = mpsc::unbounded();
    let (mut said, mut calls) = (String::new(), Vec::new());
    let handle = async {
        while let Some(event) = events.next().await {
            match event {
                Event::Text(text) => said.push_str(&text),
                Event::Reading(url) => calls.push(url),
                Event::Call(call) => {
                    calls.push(call.name.clone());
                    let result = tool(&call.name, &call.args);
                    call.answer(result);
                }
            }
        }
    };
    let asked = agent.ask(conversation, question(text), sender);
    let (result, ()) = futures::join!(asked, handle);
    (result, said, calls)
}

#[tokio::test]
async fn tools_run_and_the_conversation_only_grows() {
    let api = MockHttpClient::new();
    api.push_message_stream(reply(
        "tool_use",
        json!([
            text("Looking."),
            call("t1", "read_map", json!({})),
            call("t2", "add_topics", json!({ "parent": 9, "outline": "- x" })),
        ]),
    ));
    api.push_message_stream(reply("end_turn", json!([text("Done now.")])));
    api.push_message_stream(reply("end_turn", json!([text("You are welcome.")])));
    let talk = Conversation::default();
    let tool = |name: &str, args: &Value| match name {
        "read_map" => Ok("[1] Root".to_owned()),
        _ => bail!("there is no topic [{}]", args["parent"]),
    };
    let (result, said, calls) = ask(&api, "claude-opus-5-6", &talk, "Expand", tool).await;
    result.unwrap();
    assert_eq!(said, "Looking.Done now.");
    assert_eq!(calls, ["read_map", "add_topics"]);
    ask(&api, "claude-opus-5-6", &talk, "Thanks", tool)
        .await
        .0
        .unwrap();

    let requests: Vec<Value> = api.requests().iter().map(|r| r.json()).collect();
    let first = &requests[0];
    assert_eq!(first["fallbacks"], "default");
    let beta = api.requests()[0]
        .header("anthropic-beta")
        .unwrap()
        .to_owned();
    assert!(beta.contains("server-side-fallback-2026-07-01"), "{beta}");
    let results = &requests[1]["messages"][2]["content"];
    assert_eq!(results[0]["tool_use_id"], "t1");
    assert_eq!(results[1]["is_error"], true);
    assert!(results[1].to_string().contains("no topic [9]"), "{results}");
    // Edited history would be refused, and would not be cached.
    for pair in requests.windows(2) {
        let [before, after] = pair else {
            unreachable!()
        };
        let before = before["messages"].as_array().unwrap();
        let after = after["messages"].as_array().unwrap();
        assert!(after.starts_with(before));
    }
}

#[tokio::test]
async fn cut_off_calls_do_not_run() {
    for stop in ["max_tokens", "refusal", "schema_enforcement_failed"] {
        let api = MockHttpClient::new();
        let content = json!([call("t1", "delete_topics", json!({ "topics": [2] }))]);
        api.push_message_stream(reply(stop, content));
        let talk = Conversation::default();
        let tool = |_: &str, _: &Value| panic!("a tool ran after {stop}");
        let (result, ..) = ask(&api, "claude-opus-5-6", &talk, "Tidy up", tool).await;
        assert!(result.is_err(), "{stop}");
        // The conversation can go on.
        api.push_message_stream(reply("end_turn", json!([text("Yes?")])));
        ask(&api, "claude-opus-5-6", &talk, "Hello", tool)
            .await
            .0
            .unwrap();
        assert!(!api.last_request().json().to_string().contains("\"t1\""));
    }
}

#[tokio::test]
async fn a_model_that_takes_over_starts_clean() {
    let api = MockHttpClient::new();
    let content = json!([
        { "type": "thinking", "thinking": "", "signature": "old" },
        text("Part"),
        call("old", "read_map", json!({})),
        { "type": "fallback", "from": { "model": "claude-opus-5-6" }, "to": { "model": "claude-opus-4-8" }, "trigger": { "type": "refusal", "category": null } },
        call("new", "read_map", json!({})),
    ]);
    api.push_message_stream(reply("tool_use", content));
    api.push_message_stream(reply("end_turn", json!([text("Done")])));
    let talk = Conversation::default();
    let tool = |_: &str, _: &Value| Ok(String::new());
    let (result, _, calls) = ask(&api, "claude-opus-5-6", &talk, "Go", tool).await;
    result.unwrap();
    assert_eq!(calls.len(), 1);
    let sent = api.last_request().json()["messages"][1]["content"].clone();
    let kinds: Vec<&str> = sent
        .as_array()
        .unwrap()
        .iter()
        .map(|block| block["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["text", "fallback", "tool_use"]);
}

#[tokio::test]
async fn failures_are_explained() {
    let api = MockHttpClient::new();
    let error = json!({ "type": "error", "error": { "type": "authentication_error", "message": "invalid x-api-key" } });
    api.push_json(401, error);
    let tool = |_: &str, _: &Value| Ok(String::new());
    let talk = Conversation::default();
    let (result, ..) = ask(&api, "claude-haiku-5-5", &talk, "Hi", tool).await;
    let error = result.unwrap_err().to_string();
    assert_eq!(error, "The API key was not accepted");
    // This model has no stand-in.
    assert!(api.last_request().json()["fallbacks"].is_null());
    assert!(Agent::new("two words", Model::by_id("")).is_err());
}

#[tokio::test]
async fn only_pages_the_user_named_are_read() {
    let api = MockHttpClient::new();
    api.push_message_stream(reply("end_turn", json!([text("ok")])));
    let tool = |_: &str, _: &Value| Ok(String::new());
    let talk = Conversation::default();
    let (result, ..) = ask(&api, "claude-opus-5-6", &talk, "Hi", tool).await;
    result.unwrap();
    let sent = api.last_request().json();
    let tools = sent["tools"].as_array().unwrap();
    let fetch = tools.iter().find(|t| t["name"] == "web_fetch").unwrap();
    assert_eq!(fetch["url_sources"]["client_tool_results"]["type"], "none");
    assert_eq!(fetch["url_sources"]["server_tool_results"]["type"], "none");
    let own = tools.iter().filter(|t| t["name"] != "web_fetch");
    assert!(own.clone().count() >= 10);
    assert!(own.clone().all(|t| t["eager_input_streaming"] == true));
}
