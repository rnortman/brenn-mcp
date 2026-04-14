//! Minimal MCP (Model Context Protocol) server framework.
//!
//! Provides a synchronous JSON-RPC 2.0 server over stdio that implements
//! the MCP tool-serving protocol. Projects define tools by implementing
//! the [`Tool`] trait and registering them with a [`Server`].
//!
//! # Example
//!
//! ```no_run
//! use mcp_server::{Server, Tool};
//! use serde_json::{Value, json};
//!
//! struct EchoTool;
//!
//! impl Tool for EchoTool {
//!     fn name(&self) -> &str { "echo" }
//!     fn description(&self) -> &str { "Echo the input back" }
//!     fn input_schema(&self) -> Value {
//!         json!({
//!             "type": "object",
//!             "properties": {
//!                 "message": { "type": "string" }
//!             },
//!             "required": ["message"]
//!         })
//!     }
//!     fn call(&self, args: Value) -> anyhow::Result<Value> {
//!         Ok(args)
//!     }
//! }
//!
//! let server = Server::new("my-tool", "0.1.0")
//!     .with_tool(EchoTool);
//! server.run().unwrap();
//! ```
//!
//! Servers can also register prompts (via the [`Prompt`] trait) for on-demand
//! reference material retrievable through `prompts/list` and `prompts/get`.

use std::io::BufRead;

use anyhow::Result;
use serde_json::{Value, json};

/// A tool that can be called via MCP.
pub trait Tool: Send + Sync {
    /// Unique tool name (used in `tools/call` dispatch).
    fn name(&self) -> &str;

    /// Human-readable description shown to the LLM.
    fn description(&self) -> &str;

    /// JSON Schema for the tool's input parameters.
    fn input_schema(&self) -> Value;

    /// Execute the tool with the given arguments. Return a JSON value
    /// on success, or an error that will be reported to the caller.
    fn call(&self, args: Value) -> Result<Value>;
}

/// Role for a prompt message.
pub enum PromptRole {
    User,
    Assistant,
}

/// A single message in a prompt response.
pub struct PromptMessage {
    pub role: PromptRole,
    pub text: String,
}

/// A prompt that can be retrieved via MCP.
pub trait Prompt: Send + Sync {
    /// Unique prompt name (used in `prompts/get` dispatch).
    fn name(&self) -> &str;

    /// Human-readable description shown to the LLM.
    fn description(&self) -> &str;

    /// Return the prompt messages.
    fn get(&self) -> Vec<PromptMessage>;
}

/// MCP server that serves tools over stdio JSON-RPC.
pub struct Server {
    name: String,
    version: String,
    instructions: Option<String>,
    tools: Vec<Box<dyn Tool>>,
    prompts: Vec<Box<dyn Prompt>>,
}

impl Server {
    /// Create a new server with the given name and version.
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
            instructions: None,
            tools: Vec::new(),
            prompts: Vec::new(),
        }
    }

    /// Set the server instructions shown to LLMs on initialize.
    pub fn with_instructions(mut self, instructions: impl Into<String>) -> Self {
        self.instructions = Some(instructions.into());
        self
    }

    /// Register a tool with the server.
    pub fn with_tool(mut self, tool: impl Tool + 'static) -> Self {
        self.tools.push(Box::new(tool));
        self
    }

    /// Register a prompt with the server.
    pub fn with_prompt(mut self, prompt: impl Prompt + 'static) -> Self {
        self.prompts.push(Box::new(prompt));
        self
    }

    /// Run the MCP server, reading JSON-RPC from stdin and writing
    /// responses to stdout. Blocks until stdin is closed.
    pub fn run(&self) -> Result<()> {
        let stdin = std::io::stdin().lock();
        let mut stdout = std::io::stdout().lock();

        eprintln!("{} MCP server started", self.name);
        self.serve(stdin, &mut stdout)?;
        eprintln!("{} MCP server shutting down", self.name);

        Ok(())
    }

    /// Serve MCP protocol over the given reader/writer pair.
    /// Extracted from `run()` so it can be tested without real stdio.
    pub fn serve(&self, reader: impl BufRead, writer: &mut impl std::io::Write) -> Result<()> {
        for line in reader.lines() {
            let line = line?;
            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            let request: Value = match serde_json::from_str(line) {
                Ok(v) => v,
                Err(e) => {
                    let resp = json!({
                        "jsonrpc": "2.0",
                        "id": null,
                        "error": {
                            "code": -32700,
                            "message": format!("Parse error: {e}"),
                        }
                    });
                    writeln!(writer, "{}", serde_json::to_string(&resp)?)?;
                    writer.flush()?;
                    continue;
                }
            };

            let id = request.get("id").cloned();
            let method = request["method"].as_str().unwrap_or("");

            match method {
                "initialize" => {
                    let mut capabilities = json!({ "tools": {} });
                    if !self.prompts.is_empty() {
                        capabilities["prompts"] = json!({});
                    }
                    let mut result = json!({
                        "protocolVersion": "2024-11-05",
                        "capabilities": capabilities,
                        "serverInfo": {
                            "name": self.name,
                            "version": self.version,
                        }
                    });
                    if let Some(instructions) = &self.instructions {
                        result["instructions"] = json!(instructions);
                    }
                    self.write_response(writer, id, result)?;
                }
                "notifications/initialized" => {
                    // No response needed for notifications
                }
                "tools/list" => {
                    let tools: Vec<Value> = self
                        .tools
                        .iter()
                        .map(|t| {
                            json!({
                                "name": t.name(),
                                "description": t.description(),
                                "inputSchema": t.input_schema(),
                            })
                        })
                        .collect();
                    self.write_response(writer, id, json!({ "tools": tools }))?;
                }
                "tools/call" => {
                    let tool_name = request["params"]["name"].as_str().unwrap_or("");
                    let args = request["params"]["arguments"].clone();

                    let tool = self.tools.iter().find(|t| t.name() == tool_name);

                    let resp = match tool {
                        Some(t) => match t.call(args) {
                            Ok(value) => json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "content": [{
                                        "type": "text",
                                        "text": serde_json::to_string_pretty(&value)?,
                                    }],
                                }
                            }),
                            Err(e) => json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "content": [{
                                        "type": "text",
                                        "text": format!("Error: {e}"),
                                    }],
                                    "isError": true,
                                }
                            }),
                        },
                        None => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": {
                                "code": -32601,
                                "message": format!("Unknown tool: {tool_name}"),
                            }
                        }),
                    };
                    writeln!(writer, "{}", serde_json::to_string(&resp)?)?;
                    writer.flush()?;
                }
                "prompts/list" => {
                    let prompts: Vec<Value> = self
                        .prompts
                        .iter()
                        .map(|p| {
                            json!({
                                "name": p.name(),
                                "description": p.description(),
                            })
                        })
                        .collect();
                    self.write_response(writer, id, json!({ "prompts": prompts }))?;
                }
                "prompts/get" => {
                    let prompt_name = request["params"]["name"].as_str().unwrap_or("");
                    let prompt = self.prompts.iter().find(|p| p.name() == prompt_name);

                    match prompt {
                        Some(p) => {
                            let messages: Vec<Value> = p
                                .get()
                                .into_iter()
                                .map(|m| {
                                    let role = match m.role {
                                        PromptRole::User => "user",
                                        PromptRole::Assistant => "assistant",
                                    };
                                    json!({
                                        "role": role,
                                        "content": {
                                            "type": "text",
                                            "text": m.text,
                                        }
                                    })
                                })
                                .collect();
                            self.write_response(writer, id, json!({ "messages": messages }))?;
                        }
                        None => {
                            let resp = json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "error": {
                                    "code": -32602,
                                    "message": format!("Unknown prompt: {prompt_name}"),
                                }
                            });
                            writeln!(writer, "{}", serde_json::to_string(&resp)?)?;
                            writer.flush()?;
                        }
                    }
                }
                _ => {
                    // Only respond to requests (those with an id), not notifications
                    if id.is_some() {
                        let resp = json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": {
                                "code": -32601,
                                "message": format!("Method not found: {method}"),
                            }
                        });
                        writeln!(writer, "{}", serde_json::to_string(&resp)?)?;
                        writer.flush()?;
                    }
                }
            }
        }

        Ok(())
    }

    /// Write a successful JSON-RPC response.
    fn write_response(
        &self,
        writer: &mut impl std::io::Write,
        id: Option<Value>,
        result: Value,
    ) -> Result<()> {
        let resp = json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": result,
        });
        writeln!(writer, "{}", serde_json::to_string(&resp)?)?;
        writer.flush()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct AddTool;

    impl Tool for AddTool {
        fn name(&self) -> &str {
            "add"
        }
        fn description(&self) -> &str {
            "Add two numbers"
        }
        fn input_schema(&self) -> Value {
            json!({
                "type": "object",
                "properties": {
                    "a": { "type": "number" },
                    "b": { "type": "number" }
                },
                "required": ["a", "b"]
            })
        }
        fn call(&self, args: Value) -> Result<Value> {
            let a = args["a"]
                .as_f64()
                .ok_or_else(|| anyhow::anyhow!("a required"))?;
            let b = args["b"]
                .as_f64()
                .ok_or_else(|| anyhow::anyhow!("b required"))?;
            Ok(json!({ "sum": a + b }))
        }
    }

    struct FailTool;

    impl Tool for FailTool {
        fn name(&self) -> &str {
            "fail"
        }
        fn description(&self) -> &str {
            "Always fails"
        }
        fn input_schema(&self) -> Value {
            json!({ "type": "object", "properties": {} })
        }
        fn call(&self, _args: Value) -> Result<Value> {
            anyhow::bail!("intentional failure")
        }
    }

    struct HelloPrompt;

    impl Prompt for HelloPrompt {
        fn name(&self) -> &str {
            "hello"
        }
        fn description(&self) -> &str {
            "A greeting prompt"
        }
        fn get(&self) -> Vec<PromptMessage> {
            vec![PromptMessage {
                role: PromptRole::User,
                text: "Say hello".to_string(),
            }]
        }
    }

    fn test_server() -> Server {
        Server::new("test-server", "0.1.0")
            .with_tool(AddTool)
            .with_tool(FailTool)
    }

    fn test_server_with_prompts() -> Server {
        test_server().with_prompt(HelloPrompt)
    }

    /// Send one JSON-RPC request and return the parsed response.
    fn roundtrip(server: &Server, request: Value) -> Value {
        let input = format!("{}\n", serde_json::to_string(&request).unwrap());
        let reader = Cursor::new(input.into_bytes());
        let mut output = Vec::new();
        server.serve(reader, &mut output).unwrap();
        let response_str = String::from_utf8(output).unwrap();
        serde_json::from_str(response_str.trim()).unwrap()
    }

    #[test]
    fn test_initialize() {
        let server = test_server();
        let resp = roundtrip(
            &server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        );
        assert_eq!(resp["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(resp["result"]["serverInfo"]["name"], "test-server");
        assert_eq!(resp["result"]["serverInfo"]["version"], "0.1.0");
        assert_eq!(resp["id"], 1);
        // No instructions set — field should be absent
        assert!(resp["result"].get("instructions").is_none());
        // No prompts registered — capability should be absent
        assert!(resp["result"]["capabilities"].get("prompts").is_none());
    }

    #[test]
    fn test_initialize_with_instructions() {
        let server = Server::new("test-server", "0.1.0")
            .with_instructions("Use this server to do things.")
            .with_tool(AddTool);
        let resp = roundtrip(
            &server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        );
        assert_eq!(
            resp["result"]["instructions"],
            "Use this server to do things."
        );
    }

    #[test]
    fn test_tools_list() {
        let server = test_server();
        let resp = roundtrip(
            &server,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
        );
        let tools = resp["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0]["name"], "add");
        assert_eq!(tools[1]["name"], "fail");
    }

    #[test]
    fn test_tool_call_success() {
        let server = test_server();
        let resp = roundtrip(
            &server,
            json!({
                "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": { "name": "add", "arguments": { "a": 2, "b": 3 } }
            }),
        );
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        let value: Value = serde_json::from_str(text).unwrap();
        assert_eq!(value["sum"], 5.0);
        assert!(resp["result"].get("isError").is_none());
    }

    #[test]
    fn test_tool_call_error() {
        let server = test_server();
        let resp = roundtrip(
            &server,
            json!({
                "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": { "name": "fail", "arguments": {} }
            }),
        );
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("intentional failure"));
        assert_eq!(resp["result"]["isError"], true);
    }

    #[test]
    fn test_unknown_tool() {
        let server = test_server();
        let resp = roundtrip(
            &server,
            json!({
                "jsonrpc": "2.0", "id": 5, "method": "tools/call",
                "params": { "name": "nonexistent", "arguments": {} }
            }),
        );
        assert!(
            resp["error"]["message"]
                .as_str()
                .unwrap()
                .contains("nonexistent")
        );
    }

    #[test]
    fn test_unknown_method() {
        let server = test_server();
        let resp = roundtrip(
            &server,
            json!({ "jsonrpc": "2.0", "id": 6, "method": "bogus/method", "params": {} }),
        );
        assert_eq!(resp["error"]["code"], -32601);
    }

    #[test]
    fn test_parse_error() {
        let server = test_server();
        let input = b"this is not json\n";
        let reader = Cursor::new(input.to_vec());
        let mut output = Vec::new();
        server.serve(reader, &mut output).unwrap();
        let resp: Value = serde_json::from_str(String::from_utf8(output).unwrap().trim()).unwrap();
        assert_eq!(resp["error"]["code"], -32700);
    }

    #[test]
    fn test_notification_no_response() {
        let server = test_server();
        let input = format!(
            "{}\n",
            serde_json::to_string(&json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            }))
            .unwrap()
        );
        let reader = Cursor::new(input.into_bytes());
        let mut output = Vec::new();
        server.serve(reader, &mut output).unwrap();
        let response_str = String::from_utf8(output).unwrap().trim().to_string();
        assert!(
            response_str.is_empty(),
            "notification should not produce a response"
        );
    }

    #[test]
    fn test_empty_lines_skipped() {
        let server = test_server();
        let req = serde_json::to_string(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}
        }))
        .unwrap();
        let input = format!("\n\n{req}\n\n");
        let reader = Cursor::new(input.into_bytes());
        let mut output = Vec::new();
        server.serve(reader, &mut output).unwrap();
        let resp: Value = serde_json::from_str(String::from_utf8(output).unwrap().trim()).unwrap();
        assert_eq!(resp["result"]["protocolVersion"], "2024-11-05");
    }

    #[test]
    fn test_multiple_requests() {
        let server = test_server();
        let req1 = serde_json::to_string(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}
        }))
        .unwrap();
        let req2 = serde_json::to_string(&json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}
        }))
        .unwrap();
        let input = format!("{req1}\n{req2}\n");
        let reader = Cursor::new(input.into_bytes());
        let mut output = Vec::new();
        server.serve(reader, &mut output).unwrap();
        let output_str = String::from_utf8(output).unwrap();
        let responses: Vec<Value> = output_str
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(responses.len(), 2);
        assert_eq!(responses[0]["id"], 1);
        assert_eq!(responses[1]["id"], 2);
    }

    #[test]
    fn test_initialize_with_prompts() {
        let server = test_server_with_prompts();
        let resp = roundtrip(
            &server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        );
        // Prompts registered — capability should be present
        assert_eq!(resp["result"]["capabilities"]["prompts"], json!({}));
    }

    #[test]
    fn test_prompts_list() {
        let server = test_server_with_prompts();
        let resp = roundtrip(
            &server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "prompts/list", "params": {} }),
        );
        let prompts = resp["result"]["prompts"].as_array().unwrap();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0]["name"], "hello");
        assert_eq!(prompts[0]["description"], "A greeting prompt");
    }

    #[test]
    fn test_prompts_get() {
        let server = test_server_with_prompts();
        let resp = roundtrip(
            &server,
            json!({
                "jsonrpc": "2.0", "id": 1, "method": "prompts/get",
                "params": { "name": "hello" }
            }),
        );
        let messages = resp["result"]["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["role"], "user");
        assert_eq!(messages[0]["content"]["type"], "text");
        assert_eq!(messages[0]["content"]["text"], "Say hello");
    }

    #[test]
    fn test_prompts_get_unknown() {
        let server = test_server_with_prompts();
        let resp = roundtrip(
            &server,
            json!({
                "jsonrpc": "2.0", "id": 1, "method": "prompts/get",
                "params": { "name": "nonexistent" }
            }),
        );
        assert_eq!(resp["error"]["code"], -32602);
        assert!(
            resp["error"]["message"]
                .as_str()
                .unwrap()
                .contains("nonexistent")
        );
    }
}
