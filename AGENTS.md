# CommandHUD Agent & Engineering Rules

> Coding discipline adapted from [DietrichGebert/ponytail](https://github.com/DietrichGebert/ponytail) (MIT License) paired with strict atomic Git commits.

## 1. Ponytail Mode — Smallest Complete Change

Write only what the task needs. The best code is the code never written.

Before editing, read the code the change touches and trace every caller, test, config, and IPC boundary it can break. Then stop at the first rung that works:

1. **Does it need to exist?** Skip unrequested options, abstractions, or "for later" scaffolding.
2. **Already in this codebase?** Reuse existing modules, types, and UI patterns.
3. **Standard library or platform feature?** Use Rust `std` / Win32 / native HTML/CSS first.
4. **Already installed dependency?** Never add a crate or npm package for a few lines of code.
5. **Can it be one clear line?** Prefer the shortest readable diff (not clever code golf).
6. **Otherwise:** Write the minimum code that works cleanly.

### Never cut
- Validation at trust boundaries (MCP `Host`/`Origin`/Bearer checks, allowlisted `shortcuts.toml`, `(pid, start_time)` checks, SQLite constraints).
- Error handling that prevents data loss or silent failures.
- One small focused test for every non-trivial branch, parser, state transition, or security check.
- Comment only the *why* when the code cannot show it; mark intentional limits as `shortcut: <limit>, <when to upgrade>`.

## 2. Git Commit Rules (Atomic & Simple)

- **1 commit = 1 small, self-contained change.** Never bundle unrelated features, refactors, docs, and formatting into one giant commit.
- **Simple imperative message** in Ponytail style:
  - Format: `<type>(<scope>): <short concrete summary>` (scope optional, lowercase, no trailing period, <= 72 chars).
  - Types: `feat`, `fix`, `refactor`, `docs`, `test`, `chore`, `ci`.
  - Examples:
    - `fix(mcp): reject requests with a browser Origin header`
    - `fix(ports): verify process start_time before killing pid`
    - `feat(tasks): cycle status with Enter in palette`
    - `docs: add AGENTS.md with ponytail rules and atomic commit policy`
- Every commit must leave `pnpm run build`, `pnpm test`, and `cargo test` green.

## 3. Reply Discipline

End every coding summary with one or two lines stating what was skipped or not checked, and any risk to know.
