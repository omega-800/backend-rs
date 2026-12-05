# Backend

Rust re-implementation of the lost.university backend API.

Tries to be a drop-in replacement for the previous Python/FastAPI backend

## Environment Variables

| Variable | Description |
| --- | --- |
| `POSTGRES_USER` / `POSTGRES_PASSWORD` / `POSTGRES_HOST` / `POSTGRES_PORT` / `POSTGRES_DB` | PostgreSQL connection settings |
| `AUTHORIZED_PARTIES` | Comma-separated list of allowed frontend origins (also used as the JWT authorized parties) |
| `CLERK_SECRET_KEY` | Clerk API secret key used to verify session JWTs and fetch user emails |
| `CLERK_PUBLISHABLE_KEY` | Clerk publishable key exposed via `GET /api/config` |

## Development

```bash
cargo run
```

## Testing

```bash
cargo test
```

## Linting

```bash
cargo fmt
cargo clippy --all-targets --all-features -- -D warnings
```

## Building

```bash
cargo build --release
```

Or build the container image:

```bash
docker build -t backend .
```
