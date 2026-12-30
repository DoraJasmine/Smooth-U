# AGENTS.md

`D:\Smooth-U\kettu-plugin\` is a clean-room, MIT-licensed Kettu Tier 2 companion plugin for Smooth U.

## Rules

- Keep everything under `D:\Smooth-U\kettu-plugin\` MIT-licensed. Never copy code from Kettu's AGPL-3.0 `src/`.
- Follow the `BridgeState` v1 protocol defined in `..\docs\kettu-bridge.md`.
- `sh.kettu/main.js` runs in Kettu's QuickJS sandbox: no `setInterval`, no `fetch`, no `Buffer`, no `crypto`, no `Intl`, no Node/DOM globals, no `import`/`export`.
- Register all `kettu.on(...)` handlers synchronously at the top level.
- Never display, persist, or log the secret `network.listen` URL, command contents, or file paths.
- Keep permissions minimal: `sessions.summary`, `usage.read`, `background`, `network.listen`, `requests.answer`.
- Omit `cursor` (do not pass `null`) on paginated calls for older Kettu compatibility.
- Verify changes with `node --test` in this folder.
