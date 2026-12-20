# clocker

Rust TUI time tracker for clocking in your hours spent on... well, any job, really.
Presumably programming, though.
Use this tool to make sure you can look back and think, "Dang, where did my life go?"

Includes a detached Discord RPC daemon so you can toggle it on, bail out of the TUI, and still flex your session/all-time numbers in `m w d h s` ("Elegant") format.

## Stuff It Does

- Add / delete jobs (`Super Cool Project`, throwaway test jobs, whatever)
- Log manual hours (`+12`, decimals, negative fixes)
- Start / stop a live job clock
- Show per-job totals, total hours, and `since`-style `Elegant` rollups
- Run Discord RPC in a detached background process (`daemon.pid` + `daemon.log`)
- Show `"Not clocking hours; total all-time is [time]"` when idle

## Build & Run

```bash
cargo build --release
./target/release/clocker

