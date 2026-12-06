# Changelog

Versions follow [SemVer](https://semver.org/): `0.MINOR.PATCH`.
A new feature bumps MINOR (0.1.0 → 0.2.0), a fix bumps PATCH (0.1.0 → 0.1.1).
Every version has a matching git tag `vX.Y.Z` and a release on GitHub.

## [0.21.0] — fonts and animated pictures
- **Font of the launcher** (Settings → Appearance → Font): 24 fonts are built in, plus the standard one, so 25 to choose from: sans-serif (Inter, Fira Sans, Fira Sans Light, Open Sans, Roboto, Carlito, Liberation Sans, DejaVu Sans, DejaVu Sans Condensed), display (Jura, Tektur, Arsenal SC, Poiret One, Comic Relief), serif (Lora, IBM Plex Serif, Liberation Serif, DejaVu Serif) and monospace (JetBrains Mono, IBM Plex Mono, Geist Mono, Liberation Mono, DejaVu Sans Mono, Anonymous Pro). Every one has Latin and Cyrillic letters (Russian and Ukrainian). The font changes at once, "Reset appearance" brings back the standard one
- The chosen font goes in front of the standard fonts of the program, so a symbol that it lacks (an emoji, an arrow) is still shown. All fonts have free licences (SIL Open Font License, DejaVu/Bitstream Vera); the texts and copyrights are in `assets/fonts/LICENSES.md`. The fonts are packed in `assets/fonts/fonts.zip` (about 3.7 MB, the program grows by that much) and are used unmodified
- **GIF avatars**: an account avatar can be an animated GIF (up to 5 MB, from 32×32 px). The file is kept as it is and played at 128×128 in the accounts list and in the side bar. A new still picture replaces the GIF and the other way round
- **GIF background**: the interface background can be an animated GIF (up to 15 MB, from 320×180 to 4096×4096 px). It is decoded in the background and shown at most 854×480 so it does not eat the memory; a GIF with very many frames loses every second frame while the whole loop keeps its length and speed
- Animations are played only while the launcher window is in focus (no work for the processor when you are in another window). Delays of 0.01 s are shown as 0.1 s, like browsers do
- The drag-and-drop window accepts GIF files for "background" and "account avatar"; the icon and the skin still take PNG, JPG and WebP only
- Tests for the GIF decoding (frames, delays, the memory limit, broken files), the player, the saved GIF avatar, the font list and archive, and that egui can read every font

## [0.20.0] — account names and own avatars
- **Name of an account**: the new **Rename** button gives an account a name of its own, for example "Main account" for the nickname `Player1`. The name is shown in the launcher (the accounts list and the account card in the side bar), the nickname moves to the small line under it. The game keeps using the nickname, so the UUID, the skin and the worlds do not change. Up to 32 characters; "Clear name" brings the nickname back
- **Own avatar**: in **Avatar**, type the path to a picture (or drag the file into the window and choose "Use as account avatar") and press Apply. PNG, JPG or WebP up to 5 MB, from 32×32 px; a picture that is not square is cropped to a square in the middle and saved as 128×128. It appears as the tile "My picture" next to the preset heads and "Auto"; "Remove picture" takes it away
- The picture is stored in the launcher folder (`avatars/`), is shown in the launcher only, and is deleted together with the account. The id of an account is checked before it is used in a file name
- Pictures are resized in premultiplied colours, so transparent parts leave no dark edge (the same fix as for mod icons)
- Old configs open as before: accounts without a name show the nickname
- Tests for the name, its cleaning, the saved avatar, the refused pictures and ids, and the premultiplied colours

## [0.19.0] — shared mods, screenshots, icon fix
- **Shared mods** (new tab): a set of mods for each mod loader, with tabs **Forge**, **NeoForge** and **Quilt**. Search on Modrinth or CurseForge, press Add; Delete takes a mod out of the set
- The set is added to every new instance with the same loader: on the first launch the newest file for the Minecraft version of THAT instance is installed (the set keeps projects, not files). The option "Shared mods" in the instance form is on for new instances and off for the old ones
- Each mod is handled once per instance (a marker file in the instance), so a mod you deleted does not come back. A mod that has no file for the version is skipped and written to the launch log; a network problem is tried again at the next launch. A new mod added to the set later also reaches the existing instances that have the option on, at their next launch. Changing the Minecraft version or the loader of an instance starts it over
- **Screenshots** (new tab): the gallery of the selected instance, newest first, 12 per page, only the pictures of the open page are loaded. Click a picture for the big view with previous / next, Open folder and Delete (with a confirmation; only a picture inside the folder can be deleted)
- Fixed the dark line around mod icons: transparent pixels were averaged in as black when the icon was shrunk, and a frame was drawn around the icon. Icons are now shrunk in premultiplied colours, small pixel-art icons are enlarged without blurring, and the frame is gone
- Search can work without a game version (used by the shared mods)
- Tests for the icon edge, the set of shared mods, the marker file, the screenshot list and the safe delete, and for old configs without the new fields

## [0.18.0] — icons of installed files
- The list of installed mods shows the icon of every mod next to its name, so mods can be told apart at a glance
- The picture is taken from inside the file itself (the icon that the mod declares in `fabric.mod.json`, `quilt.mod.json`, `mods.toml` or `mcmod.info`), so it works for mods from any source and nothing is downloaded
- Resource packs show their `pack.png`; a file without a picture keeps a letter on a plain square
- Icons of disabled files are dimmed; the pictures load in the background and are shrunk to 64×64 pixels (at most 1 MB per picture)
- Tests for reading the descriptions of the four mod formats and the pictures inside files

## [0.17.0] — which mod crashed the game
- After a crash the launcher names the mod that most likely caused it, in the error window and in the launch log (`logs/launches`, and the copy in `logs/crashes`)
- Clues, from the most reliable: suspects named by the crash report (Forge, NeoForge), problems reported by the mod loader (`Mod 'X' (id) requires ...`, `Mod file:`), a failed Mixin (`Mixin apply for mod X`), the first mod in the stack trace. Up to 4 suspects are listed, each with the reason
- The stack trace is matched to the mod files by the file name, the Forge transformer name, the folder of the class and the Mixin method name
- When the game ran out of memory, no mod is blamed by the stack trace
- Everything is read on this computer, nothing is sent anywhere
- The text after a crash (mod lines and possible cause) is translated too
- Tests for every clue and for a whole crash folder

## [0.16.0] — launcher update check
- On start the launcher asks GitHub for the latest published release and shows a notice with a link to its page when the number is higher than the running version (a tag like `test` is ignored, only version-like tags are compared)
- Nothing is downloaded or installed automatically, the notice can be dismissed with **Later**
- **Settings → Updates**: a switch for the check on start and a **Check now** button
- Only a GitHub page can be opened from the notice
- The terms of use mention the new contact with GitHub, so they are shown again after the update

## [0.15.0] — resource packs and shaders
- The mods page became the **Content** page with a type switch: **Mods**, **Resource packs**, **Shaders**, **Modpacks**
- Resource packs and shaders are searched and installed from Modrinth and CurseForge into the selected instance (`resourcepacks`, `shaderpacks`), with the same icons, and the installed ones are listed with enable, disable and delete
- File names from the internet are reduced to a plain name, so a file can never be written outside the target folder
- Tests for the folders and file types of every content type

## [0.14.0] — modpacks from the launcher
- Modpacks can be searched on Modrinth or CurseForge and installed with one button: the launcher downloads the newest file and imports it as a new instance with the usual import window and progress
- Works with the same safety checks as importing a file (allowed hosts, paths checked), and the downloaded file is removed afterwards

## [0.13.0] — update mods with one click
- **Check for updates** above the installed mods: the newest compatible version of every enabled mod is looked up on Modrinth by the SHA-1 checksum of the file, so it works for mods from any source that Modrinth knows
- **Update** next to a mod and **Update all**; the new file is downloaded and verified first and only then the old one is removed, so a failed download leaves the old mod in place
- Mods that Modrinth does not know are not checked

## [0.12.0] — languages
- The interface can be switched between **English**, **Русский** and **Українська** in **Settings → Language**, and it changes at once
- The terms of use are shown in the chosen language
- On the first start the language of the system is used if it is Russian or Ukrainian
- All texts live in one table (`src/i18n_data.rs`); a text without a translation is shown in English, so nothing breaks
- Tests check the table (the same placeholders in every language, no duplicates) and the matching of texts with changing parts

## [0.11.1] — release workflow
- The release build starts for a tag with any name (the `v` prefix is no longer needed) and also when a release is published in GitHub for an existing tag
- The release is created at once if it does not exist yet, and each of the four builds uploads its files into it as soon as it is ready, without waiting for the others
- File names use the tag name with characters that are not allowed in file names replaced by `-`
- A tag that differs from the version in `Cargo.toml` no longer stops the release, a warning is shown instead
- A failed build provenance attestation (for example in a private repository) no longer breaks the release
- The builds do not keep the repository token in the git configuration

## [0.11.0] — mod icons
- The mod search results show the icons of the mods, taken from Modrinth or CurseForge
- The icons load in the background, so the results appear at once and the pictures arrive a moment later. Until then (or if a mod has no icon) a letter on a plain square is shown
- Safety: icons are downloaded only over https from the image servers of Modrinth and CurseForge, a redirect to another host is refused, every icon is limited to 1 MB and shrunk to 64×64 pixels
- Tests for the allowed hosts, the image decoding and the hand-over of finished icons

## [0.10.0] — Microsoft sign-in
- A separate **Microsoft account** block at the top of **Accounts**: sign in with a licensed Minecraft account and play on online-mode servers
- Sign-in through Microsoft's own page with a short code (device code flow): the launcher never sees the password. The code can be copied, the page opened with one button, and the sign-in cancelled at any time
- The sign-in is renewed silently before each launch, so it does not have to be repeated. A broken or expired sign-in is reported before the long downloads start
- The game is started with the real Minecraft token, name and UUID of the profile. The token is hidden in the launch log, and the temporary @argfile that could contain it is deleted when the game exits
- The tokens are stored in a separate file per account (`auth/<uuid>.json`, owner-only on Linux and macOS), not in `config.json`. Deleting the account deletes the file
- Clear messages for the usual problems: no Xbox profile, child account, unavailable country, no Minecraft purchase, an application that Mojang has not approved
- The Azure application ID is entered in **Accounts → Microsoft account** or built in with the `FERRUM_MS_CLIENT_ID` environment variable; the release workflow passes the repository variable of the same name. It has to be approved by Mojang, see README → Microsoft sign-in
- Accounts show their type (Microsoft, offline, temporary). The Skin button is hidden for Microsoft accounts, their skin is changed on minecraft.net
- The terms of use mention Microsoft sign-in and how the tokens are stored, so they are shown again after the update

## [0.9.1] — new avatar set
- Added avatars: Axolotl, Cat and Wolf
- Removed the Steve and Alex avatars. An account that had one of them now shows **Auto** (the face of the skin, or the first letter of the nickname); nothing else changes, and the account can pick a new avatar at any time
- 11 avatars in total; `assets/avatars-preview.png` is updated

## [0.9.0] — account avatars
- A new **Avatar** button in **Accounts**: choose a head for the account from 10 presets (Steve, Alex, Creeper, Zombie, Skeleton, Enderman, Pig, Villager, Slime, Blaze) or **Auto** (the face of the skin, or the first letter of the nickname)
- The chosen avatar is saved with the account (`avatar` field in `config.json`) and is shown in the side panel and in the accounts list. Old configs work as before: no avatar means Auto
- The heads are simplified 8×8 pixel art drawn in code (`src/avatar.rs`); `assets/avatars-preview.png` shows all of them
- Tests check that every picture is well formed (8×8, every character is in the palette, ids are unique)
- GitHub Actions: the release is now published by one separate job after all builds finish (four parallel jobs could race and leave duplicate or incomplete releases)
- GitHub Actions: the release workflow checks that the tag matches the version in `Cargo.toml`
- GitHub Actions: builds only get read access to the repository, only the publishing job can write; actions are updated to current major versions (checkout 6, upload-artifact 7, download-artifact 8, action-gh-release 3, attest-build-provenance 4)
- GitHub Actions: CI cancels outdated runs for the same branch and can be started by hand

## [0.8.0] — full English translation
- The whole launcher interface is translated to English: sidebar and pages, all windows and dialogs, buttons, hints, status messages and the terms of use shown on first start
- Error messages, the launch log and the crash hints are in English too
- Play time and "last launched" are shown in a short English form: `12h 30m`, `5 min ago`
- Background palettes and accents have English names: Graphite, Midnight, Pine, Burgundy, Light, AMOLED, Ocean, Sakura, Sand, Neon; Rust, Patina, Brass, Cobalt, Heather, Rose, Lime, Cyan, Crimson
- README, the terms of use (`TERMS.md`), this changelog and the comments in the source code are translated as well
- README no longer contains the section about publishing a release to GitHub

## [0.7.0] — play time, new looks, code hardening
- Play time tracking for every instance: on the card, in the selected instance panel and a total on the page. The time is written every 30 seconds and is reconciled exactly when the game exits, so it is not lost even if you close the launcher
- Launch counter for every instance
- 5 new background palettes: AMOLED, Ocean, Sakura, Sand, Neon (10 in total) and 4 new accents: Rose, Lime, Cyan, Crimson (9 in total)
- Corner style: sharp, soft, round
- The accent glow at the top of the page can be turned off
- An instance cannot be deleted while it is launching or the game is running in it
- Background threads are protected from panics: on an internal error the launcher shows it instead of hanging on "Preparing…"
- Downloads are retried with a pause after network failures
- Old launch and crash logs are removed automatically (the last 40 launches and 20 crashes are kept)
- New instances get a guaranteed unique id
- Places where corrupted data could cause a panic are fixed (hash slices, poisoned locks)

## [0.6.1] — fixes
- Fixed the launch of NeoForge and new Forge versions: the error `Modules minecraft and _1._21._1 export package…`. The vanilla jar no longer ends up on the classpath for these loaders
- Natives libraries are taken only for your platform and architecture. Before, the DLLs for x64, arm64 and x86 overwrote each other. Old natives folders are recreated automatically
- Library paths no longer mix `/` and `\`
- Version compatibility: old configs are read by the new version, and on a format mismatch a copy `config.backup-…json` is made and everything that can be read is kept
- Unknown fields from configs of other versions are preserved on save
- Instances created by old versions do not get Sodium and OptiFine installed on their own
- The config is written through a temporary file, an interrupted write does not corrupt the old one
- A very long command line on Windows is passed through an @argfile
- On a crash the error window suggests a likely cause (memory, Java version, mod conflict, etc.)
- The author details are embedded into the `.exe`: ArturOriginos, description, copyright and manifest
- Releases now include files with SHA-256 checksums and build provenance attestation (GitHub attestation)

## [0.6.0] — modpack export and skins
- Export an instance to `.mrpack`: the "Export" button on the "Instances" page
- Mods are found on Modrinth by checksum and go into the archive as links, not as files
- Optionally the archive also gets mods that are not on Modrinth, settings, resource packs, shaders, `options.txt`
- Skins for offline accounts: PNG 64×64 or 64×32, the "Skin" button in "Accounts" or dragging a file into the window
- The face of the skin is shown in the account avatar
- In the game the skin is shown by the CustomSkinLoader mod, which the launcher installs itself for instances with Fabric, Quilt, Forge and NeoForge

## [0.5.0] — modpack import
- Import of Modrinth (`.mrpack`) and CurseForge (`.zip`) modpacks: the "Import" button on the "Instances" page or dragging a file into the window
- Before importing, the name, game version, loader and number of files are shown
- The loader version is exactly the one from the modpack
- Mods are downloaded in parallel with checksum verification, settings from `overrides` are copied into the instance
- Files that failed to download do not break the import: they go into the report
- Protection: paths are checked for escaping the instance folder, for `.mrpack` only `cdn.modrinth.com`, `github.com`, `raw.githubusercontent.com`, `gitlab.com` are allowed
- An unfinished instance is deleted on error

## [0.4.2] — CurseForge key
- Removed the ability to embed a CurseForge key at build time: a shared key in a public file violates the CurseForge rules and can be extracted from the program. Now the key belongs only to the user, in the settings

## [0.4.1] — tests
- Automated logic tests: Java versions, library rules, profile merging, argument substitution, UUIDs, temporary accounts, image limits
- GitHub Actions runs `cargo test` on Windows, Linux and macOS

## [0.4.0] — custom images
- Custom interface background: any picture and an adjustable dimming
- Custom launcher icon (window, taskbar, side menu)
- Pictures can be dragged right into the launcher window
- Icon limits: PNG, JPG or WebP, up to 5 MB, strictly square, from 128×128 to 2048×2048 px
- Background limits: PNG, JPG or WebP, up to 10 MB, from 800×450 to 7680×4320 px
- Clear messages when a picture does not fit

## [0.3.0] — new interface and color customization
- Redesigned interface: a side menu with icons, instance cards with an emblem and colored loader tags, smooth hover, a "Play" button with a glow
- Custom interface color: 5 ready-made accents and any color from a palette
- 5 background palettes: Graphite, Midnight, Pine, Burgundy, Light
- Interface scale from 90% to 150%
- A "Reset appearance" button

## [0.2.0] — icon, logs and optimization
- New application icon (window, taskbar, `.exe` on Windows)
- Terms of use on first start
- A log of every launch in `logs/launches`
- On a game crash a separate folder in `logs/crashes`: the launch log, `latest.log`, `crash-reports`, `hs_err`
- Automatic installation of Sodium (Fabric, Quilt, NeoForge) and OptiFine (Forge), turned on with a checkbox in the instance
- "Open logs folder" buttons in the settings and in the error window

## [0.1.0] — first release
- Launching Minecraft: Vanilla, Fabric, Quilt, Forge, NeoForge
- Instances with any name, their own folder, RAM and JVM arguments for each
- Mods from Modrinth and CurseForge right in the launcher (with required dependencies)
- Enabling, disabling and deleting installed mods
- Offline accounts and temporary accounts (deleted after 24 hours)
- Automatic selection and download of the required Java (8 / 17 / 21)
- Settings: memory, window size, fullscreen, minimizing on launch, interface color
- Release builds for Windows, Linux and macOS through GitHub Actions

## Plan
- 1.0.0 — stable release
