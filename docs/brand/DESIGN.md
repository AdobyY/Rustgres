---
name: "Rustgres — Calm Workspace"
description: "Light-first, Apple macOS-inspired PostgreSQL workspace with Warm Oat and Soft White surfaces, Sage Green accents, and restrained typography."
---

## Overview

Rustgres ("A calmer place for PostgreSQL") is a warm, approachable, macOS-native PostgreSQL IDE designed for developers who spend hours writing SQL, inspecting schemas, and reviewing query results. Inspired by Apple Notes, Things 3, Craft, Linear, and TablePlus, the workspace replaces harsh dark-mode hacker aesthetics with soft, tactile paper-like surfaces (`Warm Oat` and `Soft White`), `Sage Green` accents, `Soft Clay` highlights, and quiet, generous spacing.

The interface is **light-first**, with a corresponding warm charcoal and subdued sage dark theme.

## Colors

The palette is anchored by the core Rustgres tokens: `sage-green` (`#718779`), `warm-oat` (`#F3F1EA`), `soft-white` (`#FDFCFA`), `dark-ink` (`#303832`), `muted-stone` (`#85877E`), `soft-clay` (`#D49A7D`), `pale-sage` (`#E6EDE7`), and `subtle-border` (`#E7E3DA`). Text pairs use WCAG AA compliant tones derived from the same warm neutral and sage spreads, while SQL syntax colors stay muted and harmonious against `Soft White`.

```yaml
colors:
  sage-green: "#718779"
  warm-oat: "#F3F1EA"
  soft-white: "#FDFCFA"
  dark-ink: "#303832"
  muted-stone: "#85877E"
  soft-clay: "#D49A7D"
  pale-sage: "#E6EDE7"
  subtle-border: "#E7E3DA"
  accent: "#718779"
  success: "#3E6B4F"
  on-success: "#FFFFFF"
  success-container: "#E6EDE7"
  on-success-container: "#21352A"
  warning: "#9E6B51"
  on-warning: "#060606"
  warning-container: "#F7EAE2"
  on-warning-container: "#4C2611"
  info: "#4E6356"
  on-info: "#FFFFFF"
  syntax-keyword: "#375B46"
  syntax-function: "#7A5238"
  syntax-string: "#4E6B52"
  syntax-number: "#9E6240"
  syntax-comment: "#6B6E66"
  syntax-operator: "#5D5F57"
  light:
    primary: "#4E6356"
    on-primary: "#FFFFFF"
    primary-container: "#E6EDE7"
    on-primary-container: "#21352A"
    secondary: "#82533A"
    on-secondary: "#FFFFFF"
    secondary-container: "#F5E6DD"
    on-secondary-container: "#4C2611"
    tertiary: "#5D5F57"
    on-tertiary: "#FFFFFF"
    tertiary-container: "#EAE7DF"
    on-tertiary-container: "#303832"
    error: "#BA1A1A"
    on-error: "#FFFFFF"
    error-container: "#FBE9E7"
    on-error-container: "#690005"
    background: "#F3F1EA"
    on-background: "#303832"
    surface: "#F3F1EA"
    surface-dim: "#EAE7DF"
    surface-bright: "#FDFCFA"
    surface-container-lowest: "#FDFCFA"
    surface-container-low: "#F8F6F0"
    surface-container: "#F3F1EA"
    surface-container-high: "#ECE9E0"
    surface-container-highest: "#E6EDE7"
    on-surface: "#303832"
    surface-variant: "#E7E3DA"
    on-surface-variant: "#5D5F57"
    outline: "#6E7068"
    outline-variant: "#E7E3DA"
    inverse-surface: "#303832"
    inverse-on-surface: "#FDFCFA"
    inverse-primary: "#9AB1A2"
  dark:
    primary: "#9AB1A2"
    on-primary: "#0B1F15"
    primary-container: "#374B3F"
    on-primary-container: "#D1E8D8"
    secondary: "#D99E81"
    on-secondary: "#321202"
    secondary-container: "#4C2611"
    on-secondary-container: "#FFDBCB"
    tertiary: "#AAACA2"
    on-tertiary: "#1A1C16"
    tertiary-container: "#2F312A"
    on-tertiary-container: "#E2E3D9"
    error: "#FFB4AB"
    on-error: "#690005"
    error-container: "#93000A"
    on-error-container: "#FFDAD6"
    background: "#1A1C16"
    on-background: "#E2E3D9"
    surface: "#1A1C16"
    surface-dim: "#151712"
    surface-bright: "#2F312A"
    surface-container-lowest: "#151712"
    surface-container-low: "#1F221B"
    surface-container: "#242720"
    surface-container-high: "#2F312A"
    surface-container-highest: "#374B3F"
    on-surface: "#E2E3D9"
    surface-variant: "#363930"
    on-surface-variant: "#AAACA2"
    outline: "#8C928D"
    outline-variant: "#363930"
    inverse-surface: "#E2E3D9"
    inverse-on-surface: "#1A1C16"
    inverse-primary: "#4E6356"
```

## Typography

Rustgres uses **Inter** (a clean, SF Pro-inspired geometric sans-serif) for all UI labels, headings, and navigation, and **JetBrains Mono** strictly for SQL code, line numbers, data grid cells, and technical metadata. Numeric values carry `tabular-nums`.

```yaml
typography:
  headline-lg:
    fontFamily: "Inter"
    fontSize: 20px
    fontWeight: 600
    lineHeight: 28px
    letterSpacing: -0.3px
  headline-md:
    fontFamily: "Inter"
    fontSize: 16px
    fontWeight: 600
    lineHeight: 22px
    letterSpacing: -0.2px
  title-md:
    fontFamily: "Inter"
    fontSize: 14px
    fontWeight: 600
    lineHeight: 20px
    letterSpacing: -0.1px
  body-md:
    fontFamily: "Inter"
    fontSize: 13px
    fontWeight: 400
    lineHeight: 19px
    letterSpacing: 0px
  body-sm:
    fontFamily: "Inter"
    fontSize: 12px
    fontWeight: 400
    lineHeight: 17px
    letterSpacing: 0px
  label-lg:
    fontFamily: "Inter"
    fontSize: 13px
    fontWeight: 500
    lineHeight: 18px
    letterSpacing: 0px
  label-md:
    fontFamily: "Inter"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 16px
    letterSpacing: 0px
  label-sm:
    fontFamily: "Inter"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 15px
    letterSpacing: 0.1px
  mono-md:
    fontFamily: "JetBrains Mono"
    fontSize: 13px
    fontWeight: 400
    lineHeight: 22px
    letterSpacing: 0px
  mono-sm:
    fontFamily: "JetBrains Mono"
    fontSize: 12px
    fontWeight: 400
    lineHeight: 18px
    letterSpacing: 0px
```

## Layout & Spacing

A calm, macOS-inspired split-pane layout (`1440x900` desktop baseline) with a quiet 48px unified titlebar/header, a 272px native-feeling sidebar on `Warm Oat`, a spacious `Soft White` SQL editor canvas, a collapsible bottom results/output panel, and a subtle 28px status bar.

```yaml
spacing:
  gutter-xs: 4px
  gutter-sm: 8px
  gutter-md: 12px
  gutter-lg: 16px
  gutter-xl: 24px
  panel-pad: 14px
  header-h: 48px
```

## Elevation & Depth

Surfaces are separated primarily by gentle tonal warmth (`Warm Oat` `#F3F1EA` chrome framing `Soft White` `#FDFCFA` content) and 1px `Subtle Border` (`#E7E3DA`) hairlines. Floating menus, autocomplete popovers, and preferences sheets use `Soft White` with restrained, soft macOS-style shadows (`shadow-lg`) and no heavy dark drop shadows or glassmorphism.

## Shapes

Soft, considered corner radii give the workspace a friendly, tactile macOS feel: 6px for buttons, inputs, and sidebar items; 8px for floating menus and popovers; 12px for modals and preferences sheets; and `full` for status dots and compact environment pills.

```yaml
rounded:
  xs: 4px
  sm: 6px
  DEFAULT: 8px
  md: 10px
  lg: 12px
  full: 9999px
```

## Motion & Micro-interaction

Transitions are understated and smooth (`120ms` `ease-out` for hover/selection states, `180ms` for popovers and panels), with zero decorative looping.

```yaml
motion:
  state-change:
    duration: 120ms
    delay: 0ms
    timingFunction: ease-out
  surface-enter:
    duration: 180ms
    delay: 0ms
    timingFunction: cubic-bezier(0.2, 0, 0, 1)
```

## Voice & Content Strategy

- **Tone:** Calm, clear, and welcoming.
- **Capitalisation:** Sentence case for UI labels, menu items, and preferences; uppercase only for SQL keywords (`SELECT`, `UPDATE`, `EXPLAIN`).
- **Labels:** Concise verb-led actions (`Run Query`, `Run Selection`, `Format`, `Explain`, `Save`, `Export CSV`).

## Do's and Don'ts

- **Do** keep the SQL editor spacious, bright (`Soft White`), and distraction-free.
- **Do** use `Sage Green` and `Pale Sage` for primary actions and active tree selections, and `Soft Clay` for warm subtle accents.
- **Don't** use neon colors, pure black backgrounds, heavy shadows, or cluttered toolbars.
