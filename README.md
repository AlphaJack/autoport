![Autoport](assets/banner.webp)

# Autoport

The ultimate vehicles mod loader (replacements and add-ons) for [PengVIn](https://radicle.network/nodes/iris.radicle.network/rad%3Az2K8fticzSEZb5PF9YDFk2GHY3V3b) and [VISE](https://github.com/letilav0/VISE): drop a car mod archive into the `cars/` folder and start your game.
No need to unpack, run scripts and hope for compatibility.

Autoport reads the car packs made for other loaders and installers (zip, 7z, rar or a folder), checks them
against your game's own files, and loads them without changing those files. Two packs replacing the same
car? One wins, by priority, and the log says which. Status: early.

## Install

Example: [BMW M4 Competition (replaces Cypher)](https://gta6-mods.fr/bmw-m4-competition-%e0%b9%81%e0%b8%97%e0%b8%99-cypher-v1-0/) from gta6-mods.fr. Its page tells you to extract the zip and run `1-Install.cmd`, which writes into the game's files.  

With Autoport you skip all of that!

Autoport needs VISE 1.2.1 or later, and on Linux PengVIn 0.3.1 or later (mod ABI 1.6).

### Windows (VISE)

1. Install [VISE](https://github.com/letilav0/VISE) in your runner's folder (the one with `vodka.exe`, `larp.exe`, etc.).
2. Extract the Autoport zip into the same folder: `plugins\autoport.asi` goes next to other VISE's plugins.
3. Put car archives or folders in `<runner>\autoport\cars\`:
   ```text
   <runner>\autoport\cars\BMW-M4-Cypher-Mod_v1-1_TH-EN.zip
   ```
4. Start the game from your launcher. Autoport will generate the `<runner>\packages\autoport\` folder and log what was loaded or ignored to `<runner>\autoport\autoport.log`. Each pack can be turned off or given a priority on Autoport's page in VISE Menu or in `<runner>\autoport\settings.json`.

With Tequila, VISE runs in `tequila-win64\native\`: that is the runner folder, so `autoport.asi` goes in `native\plugins\` and cars in `native\autoport\cars\`.

If `vise-vfs.ini` sets `packages_dir`, the package goes there instead. If VISE Manager turned the package off (`packages\.disabled\autoport\`), Autoport leaves it off.

To uninstall, remove the script `plugins\autoport.asi`, the mod folder `autoport\` and the generated package `packages\autoport\`.

### Linux (PengVIn)

1. Enable the Autoport mod from the PengVIn launcher.
2. Put car archives or folders in `.pengvin/data/autoport/cars/`:
   ```text
   .pengvin/data/autoport/cars/BMW-M4-Cypher-Mod_v1-1_TH-EN.zip
   ```
3. Start the game. `.pengvin/data/autoport/autoport.log` says what loaded and what was set aside; each pack can be turned off or given a priority on Autoport's page in VISE Menu or in `.pengvin/data/autoport/settings.json`.

To uninstall, remove the Autoport mod from the PengVIn launcher and remove the folder `.pengvin/data/autoport/`

## Supported formats

Interested in which mod formats are currently supported? See [FORMATS.md](FORMATS.md).

## Modding guide

Making a vehicle mod? See [MODDING.md](MODDING.md).

## Report a problem

Open an issue with:

- the log of the launch that went wrong: `<runner>\autoport\autoport.log` on Windows, `.pengvin/data/autoport/autoport.log` on Linux (each start rewrites it: copy it first);
- the pack's name and where you downloaded it;
- your VISE version, and on Linux your PengVIn version.

## License

Autoport is licensed under [GPL-3.0-only](LICENSE). Third-party code and its licences: [THIRD-PARTY.txt](THIRD-PARTY.txt).
