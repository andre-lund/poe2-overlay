# Review queue

Checks only a human can make (ADR-0144 §5). Agents append; only the user checks an
item off. A failed check reopens the work through the plan named in the entry.

- [x] 0004-rail-redesign T4 — the 528×640 overlay draws whole over the fullscreen game (no strips, no ghosting)
      run: `npm run tauri:build -- --no-bundle && GDK_BACKEND=wayland src-tauri/target/release/poe2-overlay` — in game, Ctrl+Alt+D on any item: rail to status line all drawn
      queued: 2026-12-09, plan: docs/plans/archive/0004-rail-redesign.md
- [x] 0004-rail-redesign T6 — the price verdict, price axis and folded filters read at a glance in play
      run: the same build — in game, Ctrl+Alt+D on a rare; Change, untick a line, Search again (the old range stays struck through)
      queued: 2026-12-09, plan: docs/plans/archive/0004-rail-redesign.md
- [x] 0004-rail-redesign T9 — the waystone plate (tint, level, counts) reads at a glance in play
      run: the same build — in game, Ctrl+Alt+D on a waystone with dangerous mods, then on a harmless one
      queued: 2026-12-09, plan: docs/plans/archive/0004-rail-redesign.md
