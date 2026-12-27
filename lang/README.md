# Community UI Language Packs (`lang/`)

You can add a new interface language (German, Spanish, Russian, French, Polish, etc.) without touching any Rust code!

## How to Create a Language Pack

1. Copy `lang/template.json` to `lang/<code>.json` (for example `lang/de.json` or `lang/es.json`).
2. Fill in the empty `""` values with translations for each English key. Leave any key empty to fall back to English automatically.
3. Place the `lang/` folder next to `gta5-online-tr.exe`.
4. Right-click the tray icon → **Visuals, Hotkeys & OCR → Interface Language → Pack: `<code>`**.

## Contributing a Pack

Open a Pull Request adding `lang/<code>.json` to this repository. Maintainers can refresh `lang/template.json` anytime with:

```powershell
python scripts/extract_ui_strings.py
```
