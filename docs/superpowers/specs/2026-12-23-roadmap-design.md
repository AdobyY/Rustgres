# Roadmap: direction and changed non-goals

Date: 2026-12-23
Status: approved 2026-12-23

This document changes the [v1 design](2026-12-21-rustgres-design.md) and the
[redesign](2026-12-22-rustgres-redesign-design.md). Where they disagree, this one
wins. Everything it does not mention stays as it was. What is planned, and in
which order, is in the [roadmap](../../ROADMAP.md).

## Intent

Rustgres becomes the lightweight PostgreSQL tool that developers enjoy using:
the everyday parts of a professional client, without the weight. It does not
try to replace every feature of pgAdmin or DBeaver.

## What changes

| Before | Now |
|---|---|
| SSH tunnels are a non-goal | They are a feature |
| Server administration is a non-goal | Watching activity and locks, and cancelling or ending a session, are features. Managing roles, settings and backups is still a non-goal |
| Visual query plans are a non-goal | They are a feature, beside the text plan |
| Query parameters are a non-goal | They are a feature, always sent as real parameters |

## What stays

- **No wizards.** Import is one screen in a tab, with everything visible at once.
- **No forms for editing the schema.** Comparing schemas writes SQL for review.
  Rustgres never runs it by itself.
- **The limits** on image size, startup, first load and memory. A feature that
  is not in use costs nothing: it is loaded when it is opened.
- **The page loads nothing from other sites,** and there is no telemetry.
- **One user.** Accounts, roles and shared workspaces are not decided. Nothing
  is built for them, and no feature on the roadmap will need a licence key.

## Rules for every feature

- A short design in this folder, approved before it is built.
- One pull request for each step. Steps that build on each other are stacked.
- Its own dependency only if writing the code would be worse.
- Each step is tested on the oldest and the newest supported Postgres.
- At most one open stack changes the version of the stored data.

## Order

The roadmap keeps its phases, with three changes:

1. Defects that can lose data, or that block later work, are fixed first.
2. Table statistics come before schema comparison. Both read the same parts of
   the catalogue, and statistics are the smaller step.
3. Query parameters come before snippets and parameter sets, which need them.
