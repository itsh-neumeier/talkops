# Jumps on the settings page

## Task state

- Task ID: 20261221-claude-settings-anchors
- Date: 2026-12-21
- Tool: Claude Code
- Status: Completed
- Branch: claude/settings-anchors
- Base commit: 379ea37
- Related commits or PR: Pending

## Goal

Repair the jumps on the settings page. The owner saw the fault in 1.9.3.

## Result

The menu, the search and the browser history open the correct section. The
work is local.

## Changes

- `web/src/routes/settings/+page.svelte`: the effect depends on the URL only.
- `web/src/lib/components/SettingsSearch.svelte`: the mark follows a card that
  the page replaces after loading.
- `web/src/app.css`: scroll padding for the fixed header and footer.

## Decisions

- Cause 1: `replaceState` does not change `page.url`. The effect also read
  `section`, so each menu click ran it again with the old URL. After a link such
  as `/settings?section=email` the page always went back to "E-Mail".
- Cause 2: cards got the position 0, below the fixed header.
- 1.9.3 did not change these files. The fault is probably older.

## Checks

- Passed: Playwright run against 1.9.3 (fault reproduced) and against the fix:
  menu, search, browser back. Cards are 72 px below the top, not 0.
- Passed: svelte-check, npm test (97), build, Prettier.
- STE review: full standard unavailable; review pending.

## Dependencies and open work

- None.

## Next action

Open the PR and review it.

## References

- None.
