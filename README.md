# minitrace

A minimal distributed tracing viewer written in Rust.

## Overview

minitrace is a lightweight trace collector and viewer that receives OpenTelemetry (OTLP) trace data and displays it in a web interface. It consists of a backend server and a WebAssembly frontend.

![minitrace screenshot](assets/Screenshot%202025-12-27%20at%209.15.57%20PM.png)

## Architecture

- **Backend**: Axum-based HTTP server that receives and stores traces in memory
- **Frontend**: Yew/WebAssembly application with canvas-based trace visualization
- **Shared**: Common data types for spans and traces

## Features

- OTLP trace receiver supporting both protobuf and JSON formats
- Trace list with search functionality
- Trace detail view with timeline and waterfall visualizations
- Self-instrumented (the backend traces its own requests)

## Endpoints

- `POST /v1/traces` - OTLP trace receiver
- `GET /api/traces` - List all traces
- `GET /api/traces/:id` - Get trace by ID

## Installation

### From GitHub

```sh
cargo install --git https://github.com/lukasmoller/minitrace backend
```

### From source

```sh
git clone https://github.com/lukasmoller/minitrace
cd minitrace
cargo install --path crates/backend
```

### Requirements

- Rust (stable)
- trunk (`cargo install trunk`)
- wasm32-unknown-unknown target (`rustup target add wasm32-unknown-unknown`)

The build script automatically builds the frontend with trunk, so you don't need to run any manual steps.

## Building

The frontend is embedded into the backend binary at compile time, producing a single self-contained executable.

```sh
cargo build -p backend --release
```

The resulting binary at `target/release/backend` contains everything needed to run.

To skip rebuilding the frontend (if `dist/` already exists):

```sh
SKIP_FRONTEND_BUILD=1 cargo build -p backend --release
```

## Running

```sh
# Run the release binary
./target/release/backend

# Or during development
cargo run -p backend
```

The server starts on `http://127.0.0.1:3000`.

## Configuration

Point any OpenTelemetry-compatible application to send traces to:
```
http://127.0.0.1:3000/v1/traces
```
