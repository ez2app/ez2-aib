# caddy adapt v2.11.9 fixtures (plan A route shape)

Input `*.Caddyfile`: printed by this repo's own block functions (6770f 12-02), with `__CF_RANGES__`
where the cf-only snippet's `remote_ip` ranges go. Output `*.json`: `caddy adapt --adapter caddyfile
--pretty`, caddy:2 v2.11.9, no network, run by 90856 (12-02 13:34) on those inputs with the
placeholder replaced by the snippet's 17 ranges (Cloudflare's `aib_cloud::cfonly::BUILTIN_V4`, then
`127.0.0.1/32 ::1/128`); rc 0, stderr empty. In each `ranges` array of the output, Cloudflare's
fifteen ranges (in BUILTIN_V4's order, checked when they were folded) are kept as one
`"__CF_RANGES__"` element, since the repo carries no third-party address in a file that cannot hold
the `ip-literal-ok` marker; every other byte is Caddy's own, the loopback's two ranges included. The
tests put the fifteen back and check each guard's ranges against the constants. The
`ez2_whitelabel` snippet in the input is an approximation of the entry's own. Another caddy
version: run adapt again and replace these files.

`4-health-guarded.Caddyfile` (6770f 12-02, 乙): the health block as `aib_cloud::shield::guard_blocks_with` writes it, behind `(ez2_health_src)` with two documentation addresses. `4-health-guarded.json` is caddy v2.11.9's own adapt of it (90856 14:00, rc 0, stderr empty), byte for byte; it holds no Cloudflare range, the health block importing no cf-only snippet, so that snippet's place before the block is checked on the Caddyfile text only.
