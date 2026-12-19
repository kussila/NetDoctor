# NetDoctor

[Français](README.md) · **English**

When your internet drops, can your computer still reach your router? NetDoctor checks the connection between your Windows PC, your router and the internet. The report shows **when the problem occurred**, where it most likely started and what to check next.

[View a sample report](docs/example.pdf) · [Windows x64 releases](https://github.com/kussila/NetDoctor/releases) · [Understand the results](docs/en.md)

![NetDoctor home screen with four diagnostic modes and the language selector](docs/home.png)

## Get started

1. In [Releases](https://github.com/kussila/NetDoctor/releases), download the file ending in `windows-x64.zip`. Extract the entire folder and open `NetDoctor.exe`. No installation is required.
2. Choose **English** or **Français** in the left sidebar. NetDoctor remembers your choice on this PC.
3. Select **View example** to explore a sample report offline, or **Run diagnostics** to test your connection.

The language selector is available starting with development build `0.4.0-dev.1`. Version `0.3.0` is French only.

## Which test should I run?

| What you notice | Where to start |
| --- | --- |
| Your connection just dropped | In **Diagnostics**, run a **Quick** check of your router and internet access. |
| You suspect a Wi-Fi problem | Choose **Router only**. If you can, repeat the test with an Ethernet cable and compare the results. |
| Your connection occasionally drops or slows down | Open **Monitoring** and try 30 minutes with a check every 10 seconds. Keep the PC awake. You can minimize the window. Closing it stops monitoring. |
| Some websites take a long time to open | Choose **DNS lookup** to compare how quickly different DNS services respond. |

## Read and share a report

Open **My reports** and choose a test by date. The one-page **Summary PDF** lists the incidents, suggests what to check and, when appropriate, includes a message you can send to your internet provider. The **Full PDF** adds three pages with an event log, charts and technical results.

To get the same report in French, select **Français** and export the PDF again. This works with older tests too. Existing PDF files stay unchanged.

## Measurements and privacy

NetDoctor measures response times and flags interruptions and slowdowns. You’ll need a separate test for download and upload speeds in Mbps. Internet checks use Cloudflare and Google. A single service failing to respond is insufficient evidence of a connection outage. [How to interpret the results](docs/en.md)

Your history and preferences stay on your PC in `%LOCALAPPDATA%\NetDoctor`. The services you test can see your connection’s IP address. You decide who receives a report.

## Build on Windows x64

Install [stable Rust](https://rustup.rs/), the MSVC C++ build tools and the Windows SDK. Run these commands in PowerShell from the root of the repository.

```powershell
cargo build --release --locked
.\target\release\netdoctor-gui.exe
```

The [command-line tool](docs/cli.en.md) shares the same history. To generate a sample report in English, run `.\target\release\netdoctor.exe --lang en demo --out example.pdf`.

## Project

[Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.txt) · [DM Sans font](assets/OFL.txt)
