# inky_cal

Shows calendar events and the weather on a Pimoroni Inky Impression 7.3"
(Spectra 6, 800×480) driven by a Raspberry Pi. Events come from iCal links, and
the weather comes from [Open-Meteo](https://open-meteo.com).

You build on a Mac and copy one self-contained program to the Pi. The Pi doesn't
need Rust or any libraries. It has been used on a Pi Zero 2 W; the same build
should also run on a Pi 3, 4 or 5, but not on the original Pi Zero or Pi 1.

Run the Mac commands below from this directory. In commands that connect to the
Pi, replace `pi@raspberrypi.local` with your own user and host.

## 1. Set up the Mac

You need Apple's command line tools:

```bash
xcode-select --install
```

You also need Rust, installed with [rustup](https://rustup.rs), and these two
additions for building Pi programs:

```bash
rustup target add armv7-unknown-linux-musleabihf
```

```bash
rustup component add llvm-tools
```

## 2. Configure your calendars

```bash
cp calendars.example.toml calendars.toml
```

Edit `calendars.toml` to set your calendars and, optionally, your location for
the weather and the layout. [Settings](#settings) lists everything you can set.

Anyone who has a private iCal link can read that calendar, so keep this file to
yourself. Git ignores it.

Preview the result on the Mac:

```bash
cargo run -p cal_viewer -- --calendars calendars.toml
```

To compare layouts without editing the file, add options such as `--weeks 3` or
`--event-lines 3` to that command. They take priority over the file.

## 3. Set up the Pi

Do this once, on the Pi. Turn on SPI:

```bash
sudo raspi-config nonint do_spi 0
```

The program controls the display's chip select pin itself, so Linux must leave
that pin alone. Add this line to the end of `/boot/firmware/config.txt`
(`/boot/config.txt` on Raspberry Pi OS versions before Bookworm), under `[all]`
if the file has sections:

```text
dtoverlay=spi0-0cs
```

Events are shown in the Pi's time zone. Check it, and set it if it's wrong:

```bash
timedatectl
```

```bash
sudo timedatectl set-timezone America/New_York
```

Then restart:

```bash
sudo reboot
```

## 4. Build for the Pi

On the Mac:

```bash
./deploy/build.sh
```

The program is written to
`target/armv7-unknown-linux-musleabihf/release/inky_cal`.

## 5. Try it once

Copy the program and your config to the Pi's home directory:

```bash
scp target/armv7-unknown-linux-musleabihf/release/inky_cal calendars.toml pi@raspberrypi.local:
```

Then, on the Pi:

```bash
./inky_cal calendars.toml
```

It updates the display once and exits, usually within about a minute.

## 6. Install it

This makes the display update a minute after the Pi starts, and then every hour
on the hour. Copy the systemd files from the Mac:

```bash
scp deploy/inky_cal.service deploy/inky_cal.timer pi@raspberrypi.local:
```

The remaining commands are for the Pi, in the home directory you copied the
files to. Install the program, the config (readable only by root) and the systemd
files:

```bash
sudo install -m 755 inky_cal /usr/local/bin/inky_cal
```

```bash
sudo install -D -m 600 calendars.toml /etc/inky_cal/calendars.toml
```

```bash
sudo install -m 644 inky_cal.service inky_cal.timer /etc/systemd/system/
```

```bash
sudo systemctl daemon-reload
```

Update the display through systemd to check that it works. The command returns
when the update has finished:

```bash
sudo systemctl start inky_cal.service
```

If it did, turn on the hourly updates:

```bash
sudo systemctl enable --now inky_cal.timer
```

Finally, delete the copies in the home directory, which include your private
links:

```bash
rm inky_cal calendars.toml inky_cal.service inky_cal.timer
```

## Changing things later

**New version of the program:** build it, copy it to the Pi with `scp`, and
repeat the `sudo install` command for `inky_cal`. Do this before using settings
that are new in that version, because the program rejects settings it doesn't
know.

**Calendars or settings:** edit the installed config on the Pi:

```bash
sudo nano /etc/inky_cal/calendars.toml
```

Either way, the next hourly update picks up the change. To see it right away,
run `sudo systemctl start inky_cal.service`.

**Uninstall:**

```bash
sudo systemctl disable --now inky_cal.timer
```

```bash
sudo rm -r /usr/local/bin/inky_cal /etc/inky_cal /etc/systemd/system/inky_cal.service /etc/systemd/system/inky_cal.timer
```

## Settings

These are all the settings in `calendars.toml`. Names and values must be spelled
exactly as shown, in lowercase. A file with a mistake is rejected with a message,
and the display is left as it was.

### `[[calendar]]`

Add one of these sections, with the double brackets, for each calendar.

| Setting | Required | Value |
| --- | --- | --- |
| `url` | Yes | The calendar's iCal link, starting with `https://`, `http://` or `webcal://` |
| `color` | Yes | `"black"`, `"white"`, `"yellow"`, `"red"`, `"blue"` or `"green"` |

Blue, green and red stand out best. Timed events are marked with a thin stripe,
which is faint in yellow and invisible in white. Calendars can share a color.

### `[weather]`

Leave out this section to show no weather and give the calendar the full width.

| Setting | Required | Value |
| --- | --- | --- |
| `latitude` | Yes | Degrees north, from -90 to 90; negative is south |
| `longitude` | Yes | Degrees east, from -180 to 180; negative is west |
| `units` | Yes | `"fahrenheit"` (with mph and inches) or `"celsius"` (with km/h, mm and cm) |

Coordinates are rounded to two decimals, about 1 km, before they are sent to
Open-Meteo. If they are out of range, the calendar is shown without weather.

### `[display]`

This section and everything in it is optional.

| Setting | Default | Value |
| --- | --- | --- |
| `weeks` | The whole month | Show this many weeks, from 1 to 6, starting with the current one |
| `monday_first` | `false` | `true` starts weeks on Monday instead of Sunday |
| `twenty_four_hour` | `false` | `true` shows times like `14:30` instead of `2:30p` |
| `event_lines` | `2` | The most lines of text for an event, from 1 to 6 |

Long events only use extra lines if their day has room, so fewer `weeks` leaves
more space for them. Events that span several days always use one line.

### Example

```toml
[[calendar]]
url = "https://example.com/family.ics"
color = "blue"

[[calendar]]
url = "webcal://example.com/school.ics"
color = "green"

[weather]
latitude = 40.71
longitude = -74.01
units = "fahrenheit"

[display]
weeks = 4
monday_first = false
twenty_four_hour = false
event_lines = 3
```

## Troubleshooting

See the messages from recent updates:

```bash
journalctl -u inky_cal.service -n 30
```

See when the next update is due:

```bash
systemctl list-timers inky_cal.timer
```

- **The display didn't change.** If any calendar can't be downloaded after a few
  tries, the display is left as it was. The log says why.
- **The weather is missing.** The calendar is still shown if only the weather
  can't be downloaded. The next update tries again.
- **The program can't open the display.** Check that SPI is on, that
  `dtoverlay=spi0-0cs` is set, and that you restarted afterwards. When running it
  by hand, your user must be in the `spi` and `gpio` groups, which `groups` lists.
- **`llvm-ar is missing` when building.** Run `rustup component add llvm-tools`.
  To use another copy of `llvm-ar`, set `LLVM_AR` to its path.

To test the display alone, build a program that shows the six ink colors as
stripes:

```bash
cargo build --release -p inky_draw --example stripes --target armv7-unknown-linux-musleabihf
```

Copy `target/armv7-unknown-linux-musleabihf/release/examples/stripes` to the Pi
and run it there with `./stripes`.

## Development

`cal_viewer` simulates the display on the Mac. Without options it shows a sample
calendar:

```bash
cargo run -p cal_viewer
```

In its window, Left and Right change the day, G switches between the month and
rolling weeks, C switches between real ink and ideal colors, and Esc quits. Add
`-- --help` to the command to see all options, such as saving a PNG.

Run the tests:

```bash
cargo test --workspace
```

| Crate | Purpose |
| --- | --- |
| `inky_draw` | Drives the display and converts images to its six inks |
| `ical_fetch` | Downloads iCal calendars and lists the events in a date range |
| `weather_fetch` | Downloads the weather from Open-Meteo |
| `http_get` | Downloads files for the two crates above |
| `cal_draw` | Draws the calendar and weather |
| `cal_data` | Reads the config and fetches everything `cal_draw` needs |
| `cal_viewer` | Previews the display on the Mac |
| `inky_cal` | The program that runs on the Pi |

## Weather data

Weather data by [Open-Meteo.com](https://open-meteo.com), licensed under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Its free service needs
no key, but is for non-commercial use only.

## License

This project is under the [MIT license](LICENSE).

The display driver is based on [Pimoroni's Python driver](https://github.com/pimoroni/inky),
which is also under the MIT license. Its copyright notice is in
[LICENSE-PIMORONI](crates/inky_draw/LICENSE-PIMORONI) and must be kept.
