//! Getting things through the phone app. The Car Thing itself has no way onto the internet.
use crate::link::{self, Message, Trouble};
use serde_json::Value;

/// One of the things the phone app knows how to get, by name. Answers of the web keep their status, as in
/// "status 404".
fn ask(name: &str, with: Value, secs: u64) -> Result<Message, String> {
    let l = link::current().ok_or("the phone app is not connected")?;
    l.ask(name, with, secs + 4).map_err(|t| match t { Trouble::Refused { code, .. } if code.starts_with("status ") => code, t => t.to_string() })
}
pub fn json(name: &str, with: Value, secs: u64) -> Result<Value, String> { ask(name, with, secs).map(|mut m| m.head["value"].take()) }
pub fn bytes(name: &str, with: Value, secs: u64) -> Result<Vec<u8>, String> { ask(name, with, secs).map(|m| m.blob) }
