# Rustgres redesign plan

Spec: [2026-12-22-rustgres-redesign-design.md](../specs/2026-12-22-rustgres-redesign-design.md)

## Global constraints

- Work test-first. Each task ends with its tests, `cargo fmt`, `clippy
  -D warnings`, `npm run check` and the affected browser tests passing.
- No new Rust dependencies. In the browser: `sql-formatter` and
  `@dagrejs/dagre`, both loaded on demand, and two font packages.
- Limits: 20 MB image, 1 s start, 300 KB first load, 30 MB idle, 60 MB while
  reading a million rows.
- Nothing from another site. Text contrast is at least 4.5:1 in both themes.
- Comments say why, in plain English.

## Tasks

1. **Stored data.** Version 2 of the store: history with rows, status and pin;
   a default schema per connection; saved queries. Upgrade from version 1.
2. **Masking and risky statements.** `sql::mask_secrets`, `sql::risk`, and
   `/api/split` reporting the risk of each statement.
3. **Runs.** Options per run, cancelled apart from failed, time on failures.
4. **History, saved queries and statistics over HTTP.**
5. **Refining a result.** `pg/refine.rs` and `POST /tabs/{id}/refine`.
6. **Catalogue.** Estimates and counts, column types and functions for
   completion, one-object refresh, generated statements, the diagram.
7. **Design foundation.** Tokens, fonts, icons, `Menu`, `Dialog`, brand marks.
8. **Shell.** Header, sidebar switcher, tabs, toolbar, panels, status bar.
9. **Preferences and settings.**
10. **History view and compact list.**
11. **Context menus and partial refresh.**
12. **Completion and formatter.**
13. **Results.** Sort, filter, pages, copying, display options.
14. **Saved queries.**
15. **ER diagram.**
16. **Statistics.**
17. **Rebranding.** README, contributing guide, templates, site, metadata.
18. **Images and measurements.** `scripts/screenshots.mjs`, budgets.
19. **Verification and review.**

## Interfaces between tasks

| Produced by | Used by | What |
|---|---|---|
| 1 | 3, 4 | `Store::add_history(&NewHistory)`, `HistoryStatus`, `SavedQuery` |
| 2 | 1, 13 | `mask_secrets(&str) -> String`; `split` items carry `risk` |
| 3 | 9, 13 | `Options { rowLimit, pageSize, timeoutMs, autocommit, reconnect }` |
| 5 | 13 | `{ statement, sort: { column, descending }, filters: [{ column, op, value }] }` |
| 6 | 11, 12, 15 | `catalog/statement`, `catalog/object`, `catalog/completion`, `catalog/diagram` |
| 7 | 8 to 16 | `Menu.svelte`, `Dialog.svelte`, tokens in `app.css` |
| 9 | 10 to 16 | `preferences` from `lib/preferences.svelte.ts` |
