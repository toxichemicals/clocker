# clocker

Rust TUI time tracker for burning holiday hours on projects like **Raye Linux** without losing track of where your life went.

Includes a detached Discord RPC daemon so you can toggle it on, bail out of the TUI, and still flex your session/all-time numbers in `m w d h s` ("Elegant") format.

## Stuff It Does

- Add / delete jobs (`Raye Linux`, throwaway test jobs, whatever)
- Log manual hours (`+12`, decimals, negative fixes)
- Start / stop a live job clock
- Show per-job totals, total hours, and `since`-style `Elegant` rollups
- Run Discord RPC in a detached background process (`daemon.pid` + `daemon.log`)
- Show `"Not clocking hours; total all-time is [time]"` when idle

## Build & Run

```bash
cargo build --release
./target/release/clocker

