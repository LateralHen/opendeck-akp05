![Plugin Icon](assets/icon.png)

# OpenDeck Ajazz AKP05 Plugin

An unofficial [OpenDeck](https://github.com/nekename/OpenDeck) plugin for the Ajazz AKP05
(10 LCD keys, 4 knobs, touch strip). Fork of [opendeck-akp03](https://github.com/4ndv/opendeck-akp03)
by Andrey Viktorov.

## OpenDeck version

Requires OpenDeck 2.5.0 or newer

## Supported devices

- Ajazz AKP05 (0300:3004)

## What works

| Control | OpenDeck |
|---|---|
| 10 LCD keys (120×120) | keys, 2 rows × 5 columns |
| 4 knobs: rotation | dial rotate |
| 4 knobs: press | dial down + up (the device reports no release) |
| Touch strip zones (176×112, one per knob) | dial image (shown in the knob circle in OpenDeck, like the Stream Deck+) |
| Touch strip tap | `touchTap` on the knob below (Stream Deck+ coordinates) |
| Touch strip swipes | two virtual touchpoints (1 = swipe left, 2 = swipe right): bind any action, e.g. "Switch Profile" to get pages |

Protocol notes from the reverse engineering are in `PROTOCOLLO.md` of the parent project.

## Installation

### Linux

1. Build the plugin (see below) or download a release archive
2. In OpenDeck: Plugins -> Install from file
3. Install the [udev rules](./40-opendeck-akp05.rules):
   ```sh
   sudo cp 40-opendeck-akp05.rules /etc/udev/rules.d/
   sudo udevadm control --reload-rules
   ```
4. Unplug and plug again the device, restart OpenDeck

### Windows

Close the official "Stream Dock AJAZZ" app first: only one program can drive the device at a time.

## Building

### Windows (local test build)

```powershell
.\package.ps1
```

Produces `build\com.lateralhen.plugins.opendeck-akp05.sdPlugin` and a `.zip` to install in OpenDeck.

### Linux

Prerequisites on Fedora:

```sh
sudo dnf install rust cargo gcc zip
```

Build, package and install the udev rules:

```sh
./package.sh --udev
```

Produces `build/opendeck-akp05.plugin.zip` to install in OpenDeck (Plugins -> Install from file).

Or, for a full multi-platform release package, the upstream [just](https://just.systems) recipe:

```sh
just package
```

## Acknowledgments

Based on [opendeck-akp03](https://github.com/4ndv/opendeck-akp03) and the [mirajazz](https://github.com/4ndv/mirajazz)
crate by Andrey Viktorov, in turn based on work by contributors of the
[elgato-streamdeck](https://github.com/streamduck-org/elgato-streamdeck) crate.

## License

GPL-3.0, like the upstream project.
