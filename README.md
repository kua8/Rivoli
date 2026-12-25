<div align="center">

<img src="app/assets/logo.png" width="112" alt="Rivoli logo" />

# Rivoli

**Windows Settings, rebuilt to be quick.**<br />
Shows what changed, what it was before, and puts it back with one click.

**For Windows 11**

<a href="https://github.com/sonder-studio/Rivoli/releases/latest"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/buttons/download-dark.webp" /><source media="(prefers-color-scheme: light)" srcset="docs/buttons/download-light.webp" /><img src="docs/buttons/download-dark.webp" width="127" height="48" alt="Download" /></picture></a> <a href="https://rivoli.kua8.lol"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/buttons/website-dark.webp" /><source media="(prefers-color-scheme: light)" srcset="docs/buttons/website-light.webp" /><img src="docs/buttons/website-dark.webp" width="114" height="40" alt="Website" /></picture></a>

[Features](#features) &nbsp;·&nbsp; [Get it](#get-it) &nbsp;·&nbsp; [Documentation](#documentation) &nbsp;·&nbsp; [Privacy](#privacy) &nbsp;·&nbsp; [Contributing](#contributing) &nbsp;·&nbsp; [Report a bug](https://github.com/sonder-studio/Rivoli/issues/new/choose)

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/home-dark.webp" />
  <img src="docs/images/home-light.webp" width="860" alt="Rivoli's home page with the settings that changed today" />
</picture>

</div>

<br />

Windows, updates and other apps can change your settings without telling you. Rivoli is a native settings app that keeps a list of those changes, next to the settings themselves.

## Features

| What you get | How |
| --- | --- |
| **A history of your settings** | What changed, when, and what it was before, also when Windows or another app did it. |
| **Undo** | Put an old value back from the list. If it has changed again since, Rivoli asks first. |
| **Over 150 settings in one app** | Display, sound, network, personalization, privacy, updates and more. See the [full list](docs/settings.md). |
| **Search with the switch right there** | Type a plain word like `screen` or `dark` and change the setting in the results. |
| **Safe screen changes** | A new resolution or refresh rate goes back by itself after 15 seconds unless you keep it. |
| **Admin only when needed** | Rivoli runs without admin rights. Windows asks you at the moment a setting needs them. |
| **Eight looks** | Light, dark or the same as Windows, and one look that uses your accent color. |
| **Installed or portable** | Use the setup, or one file that runs without installing. Both update with one click. |
| **Native** | Written in Rust and [Slint](https://slint.dev), with no web view. |

<table>
  <tr>
    <td><img src="docs/images/history.webp" alt="The history, with old and new values and undo buttons" /></td>
    <td><img src="docs/images/looks.webp" alt="The eight looks for Rivoli's window" /></td>
  </tr>
</table>

Rivoli doesn't replace all of Windows Settings. A few things, such as default apps, sign-in options, Windows Security and widgets, still open in Windows. The [settings list](docs/settings.md#still-opens-in-windows) says which ones.

## Get it

You need Windows 11, but no admin rights. Download one of these from the [latest release](https://github.com/sonder-studio/Rivoli/releases/latest):

| File | What it does |
| --- | --- |
| `Rivoli-Setup.exe` | Installs Rivoli just for you. Open it, press **Install**, then find Rivoli in the Start menu. |
| `Rivoli-portable.exe` | Runs as it is, with nothing to install. Put it in a folder of its own and open it. |

The portable version keeps its history, looks and log in a `Rivoli-data` folder next to it, so move the two together. You can rename the file once that folder exists.

Neither file is signed, so Windows may show "Windows protected your PC". Choose **More info**, then **Run anyway**. A PC with [Smart App Control](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003) turned on can block them completely.

**Updating:** when you open Rivoli, it asks GitHub about once a day if there's a new version. If there is, a bar appears and **Update** does the rest. Rivoli checks the size and SHA-256 of the download against what GitHub lists before it uses it. Your history and looks stay.

You can turn this off in **About Rivoli**, under **New versions**. **Look now** there checks right away. Version 0.1.0 can't update itself, so download the new setup and run it over the old one.

**Removing:** uninstall Rivoli from the installed apps in Windows Settings. Your history is kept unless you turn on **Delete its history too**. For the portable version, delete the file and its `Rivoli-data` folder. Your Windows settings stay as they are.

## Documentation

### History and undo

Every change on the **History** page says where it came from:

| Label | Meaning |
| --- | --- |
| **Here** | You changed it in Rivoli. |
| **Outside** | Windows or another app changed it while Rivoli was open. |
| **While closed** | It changed since you last had Rivoli open, so there's no exact time. |

- Rivoli can't tell which app made a change.
- It only watches while it's open. When you open it again, it compares your settings with what it saw last time.
- Changes are kept for 90 days. You can clear the list or turn it off under **What gets kept**.
- Volume and brightness are left out until you turn them on there, because they move all day.
- The history covers settings. Uninstalling an app or removing a printer, font or network isn't in it and can't be undone. Rivoli asks before it does those.

### Admin settings

Some settings belong to the whole PC, such as Remote Desktop, developer mode and most Windows Update options. When you change one, Windows shows its normal admin prompt and Rivoli makes that one change. If you say no, nothing changes.

### Looks

Open **About Rivoli**, then **Rivoli's look**, to pick the colors and light or dark mode. This only changes Rivoli's own window. Windows' themes are under **Personalization**, then **Themes**.

### Shortcuts

| Keys | What they do |
| --- | --- |
| `Ctrl+F` or `Ctrl+K` | Search |
| `Ctrl+1` to `Ctrl+9` | Open one of the first nine pages in the sidebar |
| `Alt+Left` | Go back up a page |
| `Esc` | Clear the search or close a question |

### When something doesn't work

- **"Windows kept it at …":** another app may have changed the setting straight back. Audio and monitor tools often do this.
- **Night light can't be switched:** if it was never used on this PC, turn it on once in Windows first.
- **A setting is missing:** some only show up when the PC supports them, such as HDR or touchpad options.
- **Anything else:** open an [issue](https://github.com/sonder-studio/Rivoli/issues/new/choose). The technical details are in `problems.log`, in `%LOCALAPPDATA%\Rivoli` for the installed app or in `Rivoli-data` for the portable one. Read it before you share it, because it can contain the names of your devices, networks and folders.

## Privacy

- **No account and no telemetry.** Rivoli sends nothing about you or your PC to its maker.
- **Your history stays with you,** in `%LOCALAPPDATA%\Rivoli` for the installed app, or in `Rivoli-data` next to the portable one.
- **Rivoli only contacts GitHub, for new versions.** It asks about once a day and downloads an update when you press **Update**. Your settings are never sent. It's a normal web request, so GitHub sees your IP address, like on any visit. With the switch off, it only asks when you press **Look now**.
- **Windows does the other online parts.** When you look for Windows updates or sync the clock, Rivoli asks Windows to do it.
- **Wi-Fi passwords go straight to Windows.** Rivoli doesn't keep them.

## Contributing

Bug reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has the full rules.

### Build it yourself

You need Windows 11, [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```powershell
git clone https://github.com/sonder-studio/Rivoli.git
cd Rivoli
cargo build --release
```

The app is then at `target\release\Rivoli.exe`. To make the setup from it, run `.\installer\make.ps1`, which writes `dist\Rivoli-Setup.exe`.

### Send a pull request

1. For a new feature, open an [issue](https://github.com/sonder-studio/Rivoli/issues/new/choose) first so we can agree on it. Bug fixes and documentation can go straight to a pull request.
2. Fork the repository and make a branch. Keep it to one change.
3. If you touched a setting, switch it in the real app, check that Windows really changed, and switch it back.
4. Run what the checks run:

   ```powershell
   cargo build --workspace --locked
   cargo clippy --workspace --all-targets --locked
   cargo test --workspace --locked
   ```

5. Open the pull request and fill in the template: the problem, the change, and how you tested it, with your Windows version.

Write the title as a [Conventional Commit](https://www.conventionalcommits.org/en/v1.0.0/), starting lowercase and with no period at the end:

```
fix(display): keep the refresh rate after a restart
```

### What happens next

- A check reads the title. Another one builds, lints and tests the code on Windows. Changes that only touch Markdown files or `docs` skip the build.
- If you're listed in [`.github/VOUCHED.td`](.github/VOUCHED.td), the build starts right away.
- If you aren't yet, your pull request gets the `unverified` label and the build waits until a maintainer adds the `run-ci` label. You don't need to push again.

### Where things are

| Folder | What's inside |
| --- | --- |
| `app` | The window, the pages and everything you see |
| `crates/settings` | Reads, changes and watches Windows settings |
| `crates/history` | Keeps the list of changes |
| `installer` | The setup, with its own [README](installer/README.md) |
| `design` | The logo and the scripts that draw it and the icons |
| `docs` | The settings list and pictures |

## Credits

- Interface: [Slint](https://slint.dev), used under GPL-3.0
- Windows access: [windows-rs](https://github.com/microsoft/windows-rs) by Microsoft, MIT or Apache-2.0
- Fonts: based on Inter and Geist Mono, SIL Open Font License (see [`app/assets`](app/assets))

The full list is in the app, under **About Rivoli**. Rivoli isn't made by or connected to Microsoft.

## License

[GPL-3.0](LICENSE)

<br />

<div align="center">

Made with ❤️ by [kua8](https://github.com/kua8) at [Sonder Studio](https://madebysonder.eu)

</div>
