# Rivoli's setup

One file that installs, updates and removes Rivoli. It installs for one person and never asks for admin.

```
.\make.ps1
```

This packs `target\release\Rivoli.exe` into `dist\Rivoli-Setup.exe`. For another build, use `.\make.ps1 -App path\to\Rivoli.exe`. Close to nothing is built again when only Rivoli changed.

- Rivoli goes to `%LOCALAPPDATA%\Programs\Rivoli`, with an entry in the Start menu and in Windows' installed apps.
- `Rivoli-Setup.exe --quiet` installs without a window. `Uninstall.exe --uninstall --quiet` removes it and keeps the history.
- The window borrows its look from `app/ui/parts.slint`. `design/beam.py` draws the light behind the logo.

`cargo test` checks installing, updating, rolling back and removing, all in a temporary folder.
