# minitrace

A minimal distributed tracing viewer written in Rust.

## Overview

minitrace is a lightweight trace collector and viewer that receives OpenTelemetry (OTLP) trace data and displays it in a web interface. It consists of a backend server and a WebAssembly frontend.

![minitrace screenshot](assets/screenshot.png)

## Architecture

- **Backend**: Axum-based HTTP server that receives and stores traces and logs in SQLite
- **Frontend**: Yew/WebAssembly application with canvas-based trace visualization
- **Shared**: Common data types for spans, traces, and logs

## Features

- OTLP trace and log receiver supporting both protobuf and JSON formats
- Persistent storage using SQLite database
- Trace list with search functionality
- Trace detail view with timeline and waterfall visualizations
- Log viewer with search and filtering
- Self-instrumented (the backend traces its own requests)

## Endpoints

### OTLP Receiver
- `POST /v1/traces` - OTLP trace receiver (protobuf and JSON)
- `POST /v1/logs` - OTLP log receiver (protobuf and JSON)

### REST API
- `GET /api/traces` - List all traces
- `GET /api/traces/:id` - Get trace by ID
- `DELETE /api/traces/:id` - Delete a trace
- `DELETE /api/traces` - Clear all traces
- `GET /api/logs` - List all logs
- `GET /api/logs/:id` - Get log by ID
- `DELETE /api/logs/:id` - Delete a log
- `DELETE /api/logs` - Clear all logs

### Demo Data
- `POST /api/demo-traces` - Generate demo traces
- `POST /api/demo-logs` - Generate demo logs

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

### Database

minitrace uses SQLite for persistent storage. By default, it creates a database file named `minitrace.db` in the current directory.

You can customize the database location using the `MINITRACE_DB_PATH` environment variable:

```sh
# Use a custom database path
MINITRACE_DB_PATH=/var/lib/minitrace/data.db ./target/release/backend

# Use an in-memory database (data will be lost on restart)
MINITRACE_DB_PATH=:memory: ./target/release/backend
```

### OpenTelemetry

Point any OpenTelemetry-compatible application to send traces and logs to:
```
Traces: http://127.0.0.1:3000/v1/traces
Logs:   http://127.0.0.1:3000/v1/logs
```
