# Ferrum Launcher

A Minecraft launcher written in Rust. A single executable, no Electron and no installer.

- **Instances**: any name, a separate folder, own memory and JVM arguments
- **Loaders**: Vanilla, Fabric, Quilt, Forge, NeoForge
- **Modpack export** to `.mrpack` and **skins** for offline accounts
- **Modpack import**: Modrinth (`.mrpack`) and CurseForge (`.zip`), just drag the file into the window
- **Mods**: search and install from CurseForge or Modrinth, icons in the results and in the list of installed mods, enable or disable with one click, and update them with one click
- **Resource packs and shaders**: search and install them the same way, per instance
- **Modpacks**: search Modrinth or CurseForge and install a modpack as a new instance straight from the launcher
- **Languages**: English, Russian and Ukrainian
- **Updates**: the launcher tells you when a newer version is published on GitHub
- **Fonts**: 25 fonts to choose from (24 built in, all with Latin and Cyrillic letters)
- **Animations**: GIF avatars and an animated GIF background
- **Accounts**: licensed accounts through Microsoft sign-in, offline and temporary accounts (created in the launcher, valid for 24 hours), with a choice of avatar: 11 character heads or the face of your skin
- **Java**: the required version is picked or downloaded automatically
- **Optimization**: Sodium (Fabric, Quilt, NeoForge) and OptiFine (Forge) are installed automatically
- **Accounts**: a name of your own for every account (the nickname in the game does not change), preset heads and your own picture as the avatar
- **Shared mods**: a set of mods for Forge, NeoForge and Quilt that is added to every new instance with that loader (the right version for each instance)
- **Screenshots**: a gallery of the screenshots of the selected instance with a big view, Open folder and Delete
- **Logs**: a log for every launch and a separate folder for every game crash; after a crash the launcher names the mod that most likely caused it
- **Play time** per instance and a launch counter
- **Custom images**: any background and your own icon (drag the file into the window)
- **Appearance**: your own interface color (any color from a palette), 9 ready-made accents, 10 background palettes (including light ones), corner style, scale 90–150%

## Building from source

You need [Rust](https://rustup.rs) (stable).

```bash
git clone https://github.com/ArturOriginos/ferrum-launcher
cd ferrum-launcher
cargo run --release
```

Run the logic tests with `cargo test`.

On Linux you may need these packages: `libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev`.

## CurseForge

CurseForge serves mods only with an API key. Get a free key at
<https://console.curseforge.com> and paste it into **Settings → Mods**.
Every user enters their own key: embedding a key into public builds is forbidden by the CurseForge rules.
Modrinth works without a key.

## Fonts

**Settings → Appearance → Font** has 24 built-in fonts and the standard one: sans-serif, serif, monospace and a few display fonts. They all support Latin and Cyrillic. The licences of the fonts are in [`assets/fonts/LICENSES.md`](assets/fonts/LICENSES.md).

## GIF avatars and background

An account avatar can be a GIF (up to 5 MB): the launcher plays it. The interface background can be a GIF too (up to 15 MB, from 320×180 px); it is shown in reduced size and a GIF with a lot of frames is thinned out to save memory. Animations stop while the launcher window is not in focus.

## Account names and avatars

On the **Accounts** tab, **Rename** gives an account a name that the launcher shows instead of the nickname (for example "Main account" for `Player1`); the game still uses the nickname. **Avatar** lets you choose a preset head or your own picture: type its path or drag the file into the window. The picture is kept in the launcher folder and is shown in the launcher only.

## Shared mods

Open **Shared mods**, choose the tab of a mod loader (Forge, NeoForge or Quilt), search for a mod and press **Add**. When a new instance with that loader is launched for the first time, the launcher installs the newest file of every mod of the set for the Minecraft version of the instance. The option can be switched off in the instance form (Instances → Edit). A mod that has no file for the version is skipped and noted in the launch log.

## Screenshots

The **Screenshots** tab shows the pictures from the `screenshots` folder of the selected instance (the game takes them with F2), newest first. Click one for the big view.

## Crashes

When the game exits with an error, the logs are copied to `logs/crashes` and the launcher shows the mod that most likely caused the crash with the reason, and writes the same lines to the launch log. It uses the crash report, the end of the game log and the files of the `mods` folder, all on your computer. It is a best guess: a mod that is named is the first place to look, not a proof.

## Exporting modpacks

Select an instance on the **Instances** page and press **Export**. The `.mrpack` file appears in the `exports` folder inside the launcher's data folder. Mods are looked up on Modrinth by checksum and are added to the file as links. Mods that are not there can be put inside the archive (check their license). Worlds, logs and screenshots are not exported.

## Skins

In **Accounts → Skin** choose a 64×64 or 64×32 PNG (up to 200 KB) or drag the file into the window. In the game the skin is shown by the [CustomSkinLoader](https://modrinth.com/mod/customskinloader) mod, which the launcher installs by itself for instances with Fabric, Quilt, Forge and NeoForge. The skin is visible only in your own game, other players will not see it.

## Languages

Pick **English**, **Русский** or **Українська** in **Settings → Language**; the interface changes at once, including the terms of use. The first time the launcher starts it takes the language of the system if it is Russian or Ukrainian, otherwise English. A text that has no translation yet is shown in English. The texts are in `src/i18n_data.rs` (English, Russian, Ukrainian), so adding or fixing a translation is a one-line change.

## Mods, resource packs, shaders and modpacks

The **Content** tab searches Modrinth or CurseForge. Choose the type (**Mods**, **Resource packs**, **Shaders**, **Modpacks**) and the source, search, and press **Install**. Mods, resource packs and shaders go into the selected instance (`mods`, `resourcepacks`, `shaderpacks`); a modpack is downloaded and imported as a new instance, with a progress window. Shaders need Iris (Fabric, Quilt, NeoForge) or OptiFine (Forge) in the instance.

**Updating mods.** Press **Check for updates** above the list of installed mods. The launcher looks up the newest compatible version of every enabled mod on Modrinth by the SHA-1 checksum of its file, so it works for mods that were downloaded from anywhere, as long as Modrinth knows the file. Then press **Update** next to one mod or **Update all**. The old file is removed only after the new one has been downloaded and verified. Mods that Modrinth does not know (for example files that exist only on CurseForge) are not checked.

## Launcher updates

On start the launcher asks GitHub for the latest published release and, if its number is higher than the running version, shows a notice with a link to the release page. Nothing is downloaded or installed automatically. You can turn the check off or run it by hand in **Settings → Updates**. Only releases whose tag looks like a version number (`v1.2.3`) are compared.

## Microsoft sign-in

In **Accounts → Microsoft account** press **Sign in with Microsoft**. The launcher shows a short code and a Microsoft page: open the page, enter the code, sign in and confirm. The launcher never sees your password. After that the account works on online-mode servers, and its name and UUID come from your Minecraft profile. The sign-in is renewed silently, so you do not have to repeat it before each launch.

**One-time setup: an application ID.** Microsoft sign-in needs an Azure application, and Minecraft services accept only applications that Mojang has approved. Without the approval the last step fails with `Invalid app registration`. This cannot be avoided in the launcher, so you need your own application ID:

1. In the [Azure portal](https://portal.azure.com) open **App registrations → New registration**, choose **Personal Microsoft accounts only** and leave the redirect URI empty.
2. Open **Authentication** and turn **Allow public client flows** on.
3. Copy the **Application (client) ID**.
4. Ask Mojang to approve it with the form at <https://aka.ms/mce-reviewappid> (it needs the ID). Until it is approved, sign-in will not work.
5. Paste the ID into **Accounts → Microsoft account → Application (client) ID**.

If you build the launcher yourself, you can build the ID in with the environment variable `FERRUM_MS_CLIENT_ID` (in GitHub Actions: a repository variable with this name). The ID is public, there is no client secret.

What is stored and where: the sign-in tokens are kept in a separate file per account in the `auth` folder of the data folder (readable only by you on Linux and macOS), never in `config.json` and never in the logs. They are not encrypted, so protect your computer account. Deleting an account in the launcher deletes its file. The tokens are sent only to Microsoft, Xbox and Mojang servers. The skin of a Microsoft account is changed on minecraft.net, not in the launcher.

## Avatars

In **Accounts → Avatar** pick a head for the account: Axolotl, Cat, Wolf, Creeper, Zombie, Skeleton, Enderman, Pig, Villager, Slime or Blaze. **Auto** shows the face of the account's skin, or the first letter of the nickname if there is no skin. The avatar is shown in the launcher only (side panel and accounts list) and does not change how you look in the game, that is what skins are for.

![Avatar preview](assets/avatars-preview.png)

The pictures are simplified 8×8 pixel art drawn by the launcher itself (`src/avatar.rs`), not files taken from the game.

## Importing modpacks

On the **Instances** page press **Import** or drag a file into the launcher window. Supported formats:

- `.mrpack` (Modrinth), no key needed;
- `.zip` (CurseForge), your API key is required in **Settings → Mods**.

The launcher shows the name, game version and loader, then downloads the mods and copies the settings. Files that could not be fetched are listed in a report. On CurseForge a mod author can forbid distribution through the API: such mods have to be downloaded manually into the `mods` folder.

## Custom images

In **Settings → Custom images** you can set your own background and icon. You can drag the file right into the launcher window.

| | Icon | Background |
|---|---|---|
| Format | PNG, JPG, WebP | PNG, JPG, WebP |
| File size | up to 5 MB | up to 10 MB |
| Resolution | from 128×128 to 2048×2048 | from 800×450 to 7680×4320 |
| Aspect ratio | strictly square 1:1 | any, 16:9 works best |

The icon of the `.exe` itself is set at build time (`assets/icon.ico`) and does not change while the launcher is running.

## Logs

- `logs/launches` — a log of every launch (command, Java version, game output)
- `logs/crashes/<date>_<instance>` — on a crash: the launch log, `latest.log`, `crash-reports`, `hs_err`

You can open the folder in **Settings → Data** or in the error window.

## Version compatibility

The launcher reads the configs and instances of all earlier versions. If the format of `config.json` does not fit, a copy `config.backup-<date>.json` is created next to it and everything that can be read is taken from it. Unknown fields from configs of other versions are preserved on save (since version 0.6.1). The format number is stored in the `config_version` field.

## Antivirus

New programs without a digital signature often raise suspicion in antivirus software; these are false positives. What has been done and what you can do:

- The author's name, description, copyright and icon are embedded into the `.exe`.
- Every release comes with a `.sha256` file. To verify: `certutil -hashfile ferrum-launcher-...zip SHA256` (Windows) or `shasum -a 256 -c file.sha256`.
- The files are built on GitHub Actions from open source code. The origin is confirmed with `gh attestation verify <file> --owner ArturOriginos`.
- If your antivirus complains, submit the file as a false positive: [Microsoft Defender](https://www.microsoft.com/wdsi/filesubmission), as well as the form of your antivirus. Uploading to [VirusTotal](https://www.virustotal.com) shows how many engines disagree.
- Only code signing (a paid certificate) removes the problem completely. For open source projects there are free options, for example SignPath Foundation.

## Notes

- OptiFine has no API. The launcher takes the link from the optifine.net page, and if the site changes, the automatic installation will not work. In that case download OptiFine manually into the mods folder.
- Sodium for NeoForge exists only for new game versions (1.21+).

- Offline accounts are not allowed on servers with license verification.
- The data lives in a folder whose path is shown in **Settings → Data**.
- Minecraft is a trademark of Mojang AB. This project is not affiliated with Mojang or Microsoft.

License: MIT.
