# brenn-mcp

A minimal, synchronous [MCP (Model Context Protocol)](https://modelcontextprotocol.io/)
server framework for Rust. One small library crate: a JSON-RPC 2.0 server
over stdio that serves tools and prompts to MCP clients such as Claude Code.

brenn-mcp exists primarily as the MCP layer for its sibling projects — graf
and, through it, the Brenn assistant framework — but it has no dependency on
either and works standalone for any project that wants to expose tools over
MCP without an async runtime or a protocol SDK.

Why? Because I did not want to pull in a boatload of deps, and stdio-only
MCP is dead simple.

- **~660 lines, two dependencies** (`anyhow`, `serde_json`). No tokio, no
  macros, no codegen.
- **Synchronous, stdio-only.** The server reads newline-delimited JSON-RPC
  from stdin, dispatches to your tool implementations, and writes responses
  to stdout. Logging goes to stderr. That is the whole transport story.
- **Tools and prompts.** Implements MCP `initialize`, `tools/list`,
  `tools/call`, `prompts/list`, and `prompts/get`.
- Not a client, not an HTTP/SSE transport, not a full-spec SDK. If you need
  those, use the official MCP SDKs; if you need a stdio tool server in an
  afternoon, use this.

## Usage

Add the git dependency:

```toml
[dependencies]
brenn-mcp = { git = "https://github.com/OWNER/brenn-mcp.git", rev = "..." }
```

Define a tool and run the server:

```rust
use brenn_mcp::{Server, Tool};
use serde_json::{Value, json};

struct EchoTool;

impl Tool for EchoTool {
    fn name(&self) -> &str { "echo" }
    fn description(&self) -> &str { "Echo the input back" }
    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "message": { "type": "string" } },
            "required": ["message"]
        })
    }
    fn call(&self, args: Value) -> anyhow::Result<Value> {
        Ok(args)
    }
}

fn main() -> anyhow::Result<()> {
    Server::new("my-tool", "0.1.0")
        .with_tool(EchoTool)
        .run()
}
```

Build that as a binary, then point your MCP client at it — e.g. for Claude
Code:

```bash
claude mcp add my-tool -- /path/to/my-tool
```

Servers can also register prompts (the `Prompt` trait) for on-demand
reference material via `prompts/list` / `prompts/get`, and set an
`instructions` string returned from `initialize` via
`Server::with_instructions`.

Errors returned from `Tool::call` are reported to the client as tool errors;
invalid requests get JSON-RPC error responses. Invariant violations panic —
this library fails fast rather than coercing bad input.

## Development

```bash
make check   # fmt check + clippy (-D warnings) + tests
make build
make test
```

Rust edition 2024, stable toolchain.

## License

Apache-2.0. See [LICENSE](LICENSE).
