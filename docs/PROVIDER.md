# Provider protocol

A provider is a directory under the provider root containing `provider.json`.
Nothing is compiled into the core.

## Manifest

| key            | required | meaning                                        |
|----------------|----------|------------------------------------------------|
| `name`         | yes      | unique slug                                    |
| `hosts`        | yes      | exact hosts or `*.domain` wildcards            |
| `path_prefixes`| no       | if set, the URL path must start with one       |
| `run`          | no       | argv, relative to the directory (default `./run`) |
| `timeout_secs` | no       | per-call limit, default 180                    |
| `description`  | no       | shown by `providers list`                      |

First manifest that matches a URL wins. Catch-all `"*"` host manifests sort after specific providers; within each group order is alphabetical by `name`, so
prefer a specific `path_prefixes` entry over relying on ordering.

## Wire format

One JSON object in on stdin, one out on stdout, process exits.
Success requires both exit status zero and a JSON object with `"ok":true`. stdout is limited to 1 MiB and stderr to 64 KiB. The full exchange, including stdin delivery, is timed out. Timeouts kill and reap the direct subprocess; providers must manage any descendants they create. The fetch path is absolute and points inside an isolated workspace. Write a nonempty regular audio file there. The engine does not load shared libraries. A failed selected provider is reported; the core never silently changes providers.

`providers check` exercises only `ping`, not resolve/fetch correctness. A provider can pass its handshake and still return an empty download; batch verification covers that separately. On Windows only the direct subprocess is killed on timeout. Spawned descendants are not terminated as a tree; providers must manage them. An ownership lock protects active workspaces from the startup sweep; arbitrary `.part` files belonging to other tools are never deleted.
