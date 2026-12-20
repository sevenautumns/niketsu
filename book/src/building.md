# Build Like a Pro: Your Comprehensive Guide to niketsu Deployment 🛠️

<!--
## Unleash Docker Magic 🐳

Too cool for Docker? Think again. We offer a sleek, ready-to-go Dockerfile for the intermediate relay, ensuring you're up and running in no time if you do not feel like using our self-hosted relay services.

👇 **One-Click Build**:
```bash
podman build -t niketsu-server:latest .
```
👇 **Effortless Deployment**:
```bash
podman run -p 7766:7666 niketsu-server:latest
```

For the Docker aficionados, you can even customize your setup with environment variables. Dive into our [Usage Page](usage.md#Arguments) for more details.
-->

## Requirements

Running niketsu requires an installation of [mpv](https://mpv.io/) (preferably the latest version).

## Hand-Craft Your Source Build 🚀

Join the cutting edge — build niketsu from source.
  
1. **Clone & Navigate**
    ```bash
    git clone https://github.com/sevenautumns/niketsu.git
    cd niketsu
    ```

2. **Compile**
    ```bash
    # All
    cargo build --release
    # Client only
    cargo build --release --bin niketsu
    # Relay only
    cargo build --release --bin niketsu-relay
    ```

3. **Run**
    ```bash
    ./target/release/niketsu
    ```

<br>

Want more control? Run your own niketsu relay after compiling using the instructions above:

```bash
./target/release/niketsu-relay
```

Check out the help page on the command line by using `--help` or visit the [usage web page](./usage.html).

## The Nix Nirvana 🌀

Already a Nix enthusiast? We've got you covered.

### Effortless Development

1. Install [Nix](https://nixos.wiki/wiki/Nix_Installation_Guide).
2. Clone the repository.
3. **Enter Dev-Mode**: `nix develop`
  
All you need, conveniently packed into one shell.

#### Running the Beast

- **Relay-Server**: `cargo run --release --bin niketsu-relay`
- **Client**: `cargo run --release --bin niketsu`

#### Examples for Debugging (Client only)

`cargo run --example [OPTION]`

### The Nix Build

Want even more control? Utilize our `flake.nix` to tailor your build.

- **Relay-Server**: `nix build .#niketsu-relay`
- **Client**: `nix build .#niketsu-desktop`
- **Client for Windows**: `nix build .#niketsu-desktop-windows`
- **The page for browsers**: `nix build .#niketsu-web`, as the folder to serve
- **This book**: `nix build .#niketsu-book`

These are the very builds our CI makes. The client and the page also come as a nightly, with `-nightly` after the name: it starts with the nightly's relay.

### The App for Android

Gradle builds it in a shell of its own, which brings Google's SDK under [Google's terms](https://developer.android.com/studio/terms):

```bash
# Onto the phone that adb reaches
nix develop .#android -c gradle -p client/android installDebug
# The one that is released, signed with the key that NIKETSU_KEYSTORE names
nix develop .#android -c gradle -p client/android assembleRelease -Pabis=arm64-v8a
# The nightly, which installs beside it
nix develop .#android -c gradle -p client/android assembleRelease -Pabis=arm64-v8a -Pnightly=$(git log -1 --format=%ct)
```

### The Page for Browsers

The screens of the app, in a page, on niketsu's own WebAssembly. A shell of its own again, this one without Google's SDK:

```bash
# Into client/android/web/build/page, to serve as it is
nix develop .#web -c gradle -p client/android :web:page
# The same as niketsu-web.zip, the one that is released
nix build .#niketsu-web-zip
```

Where to put it is in [Run your own relay](./usage.md#run-your-own-relay).

<br>
<hr>

**Whatever your tech stack, niketsu seamlessly integrates, empowering you to create the ultimate shared viewing experience. Build it your way, run it your way.** 🌠
