# Editing Radar

Copilot runs `bin/radar hook preToolUse` from this checkout before each tool call.
Keep the hook entry point free of static imports. Load hook dependencies inside the `try` block.
Do not change the installed Copilot hooks to work around an error.

Make changes to the executable or its imports in an isolated copy first. Run the [checks](README.md#tests) there.
Verify both a real status transition and the missing-export and timeout cases in `tests/entrypoint.test.ts`.
Install the validated files atomically, one file at a time. Add new exports before changing callers.
Remove obsolete exports last. Verify the installed hook returns silently and updates a disposable pane.
