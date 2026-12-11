# TUI Runtime Output

Never use `println!()` or `eprintln!()` between terminal raw-mode activation and
terminal restoration. Direct stdout or stderr writes corrupt the TUI frame.

Use `log_event!()` for runtime diagnostics. Logs belong in
`.sinota/log/sinota.log`.

Allowed direct-output boundaries are limited to:

- CLI parsing and help before raw mode;
- fatal startup failure before raw mode;
- shutdown messages after terminal restoration;
- final `main()` error output after terminal restoration;
- the single last-resort logging fallback in `src/core/logging.rs`.

When changing runtime error handling, verify where raw mode starts and ends
rather than inferring safety from the function name.
