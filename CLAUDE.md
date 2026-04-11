# mcp-server

Minimal MCP (Model Context Protocol) server framework. Provides a synchronous JSON-RPC 2.0 server over stdio. Projects define tools by implementing the `Tool` trait and registering them with a `Server`.

## Architecture

This is a library crate. No binary, no server process to manage.

Caller -> Server::new().with_tool(T) -> server.run()
              |
              v
         stdio (line-delimited JSON-RPC) <-> MCP client (e.g. Claude Code)

The server reads newline-delimited JSON-RPC from stdin, dispatches to registered Tool implementations, and writes responses to stdout. Logging goes to stderr.

## Building

make check — full pre-commit suite (fmt check + clippy + tests).
make build — cargo build.
make test  — cargo test.

## Principles

- Fail fast. Panic on invariant violations. No swallowed errors.
- No over-engineering. No premature abstractions. No hypothetical features.
- Scope discipline. Do what was asked, nothing more.
- No fallbacks. Invalid input is rejected, not coerced.

## Working With Claude Code

Always use Sonnet for Explore agents (Haiku is inadequate for exploration/summarization).
Prefer tools (Read, Grep, Glob, Edit) over Bash to avoid permission prompts.
Your cwd persists between commands — avoid cd in every Bash call. Stay in the project root.

## Code Standards

- Rust edition 2024, stable toolchain.
- cargo fmt -- --check must pass.
- cargo clippy -- -D warnings must pass.
- cargo test must pass.
- No unused code. No backwards-compat shims.
- Default branch: main.
