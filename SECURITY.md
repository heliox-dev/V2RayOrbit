# Security and privacy

Use private vulnerability reporting on the hosting repository if enabled. If unavailable, request a private contact from the maintainer without disclosing details publicly. Do not submit production configuration, credentials or user traffic.

This alpha assumes trusted administrator-owned config and status paths. The monitor has no listener. Its gRPC client contains only read methods and routing tests. Xray's own RoutingService also exposes management operations, so its port and the SOCKS listeners must remain isolated on loopback with trusted local clients only. Do not expose them on LAN or WAN.

The monitor sends HTTPS GET probes to configured hosts. Only choose targets you control or have permission to monitor. All targets must be suitable for regular traffic. Endpoint operators can observe probe timing. No central telemetry is sent. Status includes timing, counters and a potential outbound tag. Use opaque, nonidentifying tags.

Route checks test representative contexts. The mapping between a SOCKS port and its declared inbound tag is provisioned by the administrator. Verify it in the lab. Never use an expired or stale recommendation as authorization to change networking.
