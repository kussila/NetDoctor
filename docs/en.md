# How to read a NetDoctor report

[NetDoctor in English](../README.en.md) · [Français](mesures.md) · [Sample PDF](example.pdf)

During monitoring, compare the router and both public services **at the same time**.

| What happened | What to check |
| --- | --- |
| Your router usually responds, then stops responding at the same time as both services | Repeat the test over Ethernet or on another device connected to the same router. |
| Your router keeps responding while both services become unreachable | Check another device on the same network. If it also has trouble, note the times for your provider. |
| Only one service responds slowly | Compare with other sites you used at the same time. The delay may be specific to the service or the route to it. |
| Direct connections work, but sites take a long time to open | In **Diagnostics**, choose **DNS lookup** to compare DNS response times. |
| Your router never replies to pings, even when the internet works | Some routers filter ICMP echo requests. The local test is inconclusive in this case. |

## Reading the chart

The **Router** line shows round-trip time for an ICMP ping. The **Cloudflare** and **Google** lines show how long it takes to establish a TCP connection over IPv4 on port 443. Page four of the full PDF also lists ping results for these two services.

NetDoctor uses [Cloudflare](https://developers.cloudflare.com/1.1.1.1/ip-addresses/) and [Google Public DNS](https://developers.google.com/speed/public-dns/docs/using). The [addresses](../config/endpoints/dns.toml) are bundled at build time. Anycast routing can direct traffic to different servers. The results cannot distinguish domestic from international traffic.

## How NetDoctor counts incidents

- **Interruption** — Both TCP connections fail in at least two consecutive checks. The first check in which either connection succeeds marks recovery.
- **Slowdown** — Both connections succeed, but both take at least the configured threshold in two or more consecutive checks. The default is 150 ms.
- **Gap in readings** — The time between checks exceeds 1.5 times the expected interval or the clock moves backwards. NetDoctor starts a new series.

For example, if checks run every 30 seconds, failures at 18:00:00 and 18:00:30 followed by a reply at 18:01:00 give an estimated interruption of one minute. The actual start and end may fall between checks. Brief outages can go undetected.

If monitoring stops before the connection recovers, the final duration is unknown. These observations apply to the tested services. An interruption alone cannot establish that your provider caused the problem.

## Technical results

NetDoctor calculates statistics separately for each target and protocol.

- The failure rate excludes unavailable tests. A TCP or DNS failure can have causes other than packet loss.
- The mean and median use successful replies. The 95th percentile appears after 20 valid replies.
- Jitter is the mean absolute difference between consecutive response times. A failure or a gap breaks the sequence.
- The TCP response rate counts checks where at least one connection succeeded, out of checks where both tests were available.

The detailed diagnostic also checks IPv6 and queries `example.com.` through the system resolver, DNS over UDP and DNS over HTTPS. Cached results can speed up system lookups.

## Stored data

Each completed check goes into `history.sqlite3`. The PDF uses the local time offset at the start of the session. Raw timestamps use UTC. To inspect all readings from a long session, use the [CSV or JSON exports](cli.en.md).

The services you test can see your source IP address. NetDoctor stores the database locally without encryption. If you enter a provider or a plan in settings, PDF and JSON exports will include those fields. Review the file before sharing it.
