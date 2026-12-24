# inky_cal

Draws calendar events and weather on a Pimoroni Inky Impression 7.3" (Spectra 6,
800x480, six inks) driven by a Raspberry Pi Zero 2 W. Everything is in Rust.
README.md covers setup, installation and all config settings.

## Crates

- `inky_draw`: display driver and conversion of images to the six inks. A port of
  the `inky_e673` module of https://github.com/pimoroni/inky.
- `ical_fetch`: downloads iCal links; expands and localizes events in a range.
- `weather_fetch`: current weather and 7-day forecast from Open-Meteo.
- `http_get`: HTTPS downloads for the two fetch crates.
- `cal_draw`: draws events and weather. Has its own input types and does no I/O.
- `cal_data`: reads the config, fetches everything and converts it for `cal_draw`.
- `cal_viewer`: previews the display on the Mac.
- `inky_cal`: the Pi program. Updates the display once and exits; a systemd timer
  in `deploy/` runs it hourly.

## Commands

```bash
cargo fmt --check
cargo clippy --workspace --all-targets
cargo test --workspace
./deploy/build.sh   # Build for the Pi
```

After changing the layout, render it and look at the image:

```bash
cargo run -p cal_viewer -- --now 2026-12-22T09:00 --save target/preview.png
```

Without `--calendars`, this uses sample data that includes awkward cases. Check
both the month and `--weeks 3`.

## Rules

- `calendars.toml` holds private calendar links. Never read, print or commit it.
  Use `calendars.example.toml` or sample data instead.
- Never include URLs in error messages or logs, as they can be private.
- If a calendar can't be downloaded, leave the display as it was. Missing weather
  is acceptable; missing events are misleading.
- The Pi program must build with `deploy/build.sh`, without a C cross toolchain.
  Check this after adding or updating a dependency.
- When adding a config setting, update `calendars.example.toml`, the Settings
  section of README.md and the tests in `cal_data`.
- The project is MIT-licensed. Avoid GPL dependencies.
  Keep `crates/inky_draw/LICENSE-PIMORONI`.

## Layout decisions

- The left column is only for weather: current conditions, then seven days with
  today first. Always show wind. No moon icon, agenda, date header or month name.
- Today is highlighted in the calendar grid.
- Long single-day events wrap up to `event_lines` lines if their day has room.
  Events that span several days stay on one line.
