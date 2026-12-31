# Active limited workflow

The prepared inert materials and manifest are unchanged. The registered workflow has two additional controls: manual dispatch concurrency is isolated by its run ID (pushes use their own ref), and actual artifact upload, including a partial failure receipt, requires an independent total-byte check of at most 8 MiB including the manifest. An oversized or absent artifact fails that check. Registration alone triggers one push run; do not dispatch a duplicate. The diagnostic result is not official performance acceptance or candidate adoption.
