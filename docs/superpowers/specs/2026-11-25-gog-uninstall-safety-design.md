# GOG Uninstall Prompt Safety

## Intent

Avoid unsupported or guessed command-line options when uninstalling GOG games, especially options that could remove saved games. Use only verified quiet-uninstall behavior; preserve the uninstaller's default choice to keep saved games.

## Goals

- Inspect the GOG uninstall command sources already read from the registry and distinguish a verified quiet command from a normal uninstall command.
- Apply only documented, applicable silent flags; do not simulate keyboard or mouse input.
- Never claim that an uninstall is silent when a supported quiet path cannot be established. Explain that the game's own prompt may still require input.
- Keep uninstall-plan details and the confirmation UI consistent with the actual command path.
- Add focused tests for command selection, silent flags, and the non-quiet fallback.

## Non-goals

- Do not force an undocumented “keep saves” flag or infer one from a game's title.
- Do not automate uninstaller dialogs.
- Do not change Steam, Epic, or Windows uninstall behavior.

## Approaches

1. **Verified quiet options only (selected):** Use a quiet uninstall command only when its source/arguments support that behavior; otherwise run the normal uninstaller interactively and accurately disclose that prompts may appear. This avoids silently choosing an unsafe save-data option.
2. **Automatically answer the dialog:** Detect and interact with the uninstaller UI. This is rejected because it is fragile across games, versions, and languages, and can select the wrong choice.
3. **Append guessed flags:** Rejected because the current GOG path already uses Inno Setup's standard silent flags, which do not provide a universal custom “keep saved games” option.

## Constraints and implementation calls

- GOG registry metadata may provide `quietUninstallString` as well as a normal uninstall command; inspect both rather than treating every GOG command as guaranteed silent.
- Do not remove or modify saved games. Do not add a quiet flag unless its meaning is verified for that executable.
- Keep the change within the existing Rust uninstall-plan logic and focused tests; do not add dependencies.
- If the prompt cannot be suppressed with verified command-line behavior, preserving safety takes precedence over claiming a fully silent uninstall.
