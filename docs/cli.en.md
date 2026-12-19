# Command line

[Français](cli.md) · [Back to NetDoctor](../README.en.md)

In PowerShell, open the `console` folder from the Windows ZIP, or `target\release` if you built the project. Run `.\netdoctor.exe --lang en` to open the interactive menu in English.

The console follows your desktop language preference. Use `--lang en` or `--lang fr` to choose the language of the current command and its PDF without changing the saved preference.

## Check your connection

```powershell
.\netdoctor.exe --lang en check
.\netdoctor.exe --lang en check --local
.\netdoctor.exe --lang en check --full
.\netdoctor.exe --lang en monitor --duration 1h --interval 30s
```

Use `--local` for the router alone. The `--full` option includes DNS, IPv6 and HTTPS checks. Monitoring runs in the foreground. Press **Ctrl+C** to stop and keep completed readings.

Use `dns`, `ping --count 5` or `trace` to check DNS resolution, ping responses or the route to Google Public DNS separately. Add `--help` after a command for its options.

## Find an incident

```powershell
.\netdoctor.exe --lang en history --last 7d
.\netdoctor.exe --lang en history --session 4
.\netdoctor.exe --lang en report --session 4 --summary --out summary.pdf
.\netdoctor.exe --lang en report --session 4 --pdf --out report.pdf
.\netdoctor.exe --lang en report --session 4 --csv --out readings.csv
.\netdoctor.exe --lang en report --session 4 --json --out session.json
```

Replace `4` with the session number from your history. When you omit `--session`, the report uses the latest test containing readings. Choose a new filename for each export. Raw session values in CSV and JSON retain their original labels.

To create an offline sample without adding a session to your history, run `.\netdoctor.exe --lang en demo --out example.pdf`.

## Settings

Run `.\netdoctor.exe --lang en config --init` to create `config.toml` in the data folder. If that file is missing, NetDoctor uses the [defaults](../config/default.toml). Changes take effect on the next test.

The default folder is `%LOCALAPPDATA%\NetDoctor`. The `NETDOCTOR_DATA_DIR` environment variable applies to both interfaces. The console option `--data-dir` selects a different folder for one command.

By default, NetDoctor keeps every session. If you set `retention_days` to a positive number, the next test deletes closed sessions whose start date falls outside that period. Exported files remain on disk.
