# NetDoctor

[Français](../README.md) · [Sample report](exemple.pdf)

NetDoctor is a Windows x64 utility for investigating intermittent connection problems. It checks the local gateway and two public endpoints, Cloudflare and Google. The interface and reports are in French.

Extract the Windows ZIP and run `NetDoctor.exe`. **Voir un exemple** opens an offline example. Choose **Diagnostic** for a one-off check or **Surveillance** to record a session. Open **Mes rapports** to export a one-page summary or a four-page report.

The live chart shows ICMP round-trip time to your gateway and TCP connection times to the two public endpoints. NetDoctor measures latency and reachability. It cannot tell you your download speed or identify the cause of every outage.

The desktop app and the optional [command-line tool](cli.md) share the same local database in `%LOCALAPPDATA%\NetDoctor`. Version 0.3.0 is unsigned.

## Build

Use stable Rust with the MSVC C++ build tools and Windows SDK.

```powershell
cargo build --release --locked
.\target\release\netdoctor-gui.exe
```

Run the offline tests with `cargo test --locked`. See [CONTRIBUTING.md](../CONTRIBUTING.md) for the project layout.
