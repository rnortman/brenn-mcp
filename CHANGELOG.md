# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-07-19

Initial public release.

### Added

- Synchronous MCP (Model Context Protocol) server over stdio: reads
  newline-delimited JSON-RPC 2.0 from stdin, writes responses to stdout, logs
  to stderr. No async runtime.
- `Tool` trait and `Server` builder for registering and serving tools.
- Supported MCP methods: `initialize`, `tools/list`, `tools/call`,
  `prompts/list`, `prompts/get`.
- Optional `instructions` field on the `initialize` response.

[0.1.0]: https://github.com/rnortman/brenn-mcp/releases/tag/v0.1.0
