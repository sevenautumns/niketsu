# niketsu-relay

The relay is where the users of a room find each other. It keeps the rooms
and their passwords, and introduces a user to the host of its room so that
the two connect directly. It carries nothing of a room between them: no
playback, no chat, no video.

The whole of how to run one, with the configuration of nginx, is in the book:
[Run your own relay](https://sevenautumns.github.io/niketsu/usage.html#run-your-own-relay)
(`book/src/usage.md` in this repository). This page is the short of it.

## Run it

```bash
cargo build --release --bin niketsu-relay   # or: nix build .#niketsu-relay
./target/release/niketsu-relay
```

Users then set **Relay** and **Port** in their settings to its address.

## What to open

| Port | For | Flag |
|---|---|---|
| `7766`, TCP and UDP | niketsu on a computer or a phone | `--port` |
| `3478`, UDP | STUN: a user's niketsu asks where the internet sees it, which a browser needs | `--stun-port` |
| `443`, TCP | browsers, over a WebSocket with TLS that nginx brings | none: nginx's |

The relay takes WebSockets without TLS on TCP `7767` (`--websocket-port`).
Keep that port closed to the outside and let nginx pass on to it from `443`;
the `server` block for it, with its limits, is in the book.

Users of the desktop client and the app alone need `7766` and nothing else.
`3478` and nginx are for users in a browser. If the port for STUN or for
WebSockets is taken, the relay says so and runs on without it.

## Configuration

`~/.config/niketsu-relay/config.toml`, written on the first start:

```toml
keypair = [] # the relay's identity; leave it to the relay
port = 7766
stun_port = 3478
websocket_port = 7767
```

`-t` sets how much the relay logs to the terminal, as in `-t debug`.

## Versions

A relay of 1.0.0 and a niketsu older than that do not get along, either way
round: the older niketsu needs the relay to carry its connections, which this
relay does not, and a newer niketsu is told by an older relay that the relay
needs a newer version. Update the relay together with its users.
