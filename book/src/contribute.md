# Contribute to niketsu 🚀

> Level up your game—be part of something epic. 🌟

## Code Slingers Welcome 🛠 

Got the chops in Rust? Perfect. Your expertise can elevate this project to the next stratosphere. 🌌

To start:
```bash
git clone https://github.com/sevenautumns/niketsu.git
cd niketsu
```

## Bug Busters 🐛

Spotted a glitch in the matrix? Report it, soldier. 🎯

Open up a [bug report](https://github.com/sevenautumns/niketsu/issues/new).

## Feature Aficionados 💡

Got an idea for a killer feature? We're all ears. 📣

Submit a [feature request](https://github.com/sevenautumns/niketsu/issues/new).

## Pull Request Prodigies 🤝

Got code? Make a PR. Guidelines:

1. Fork the repo 🍴
2. Branch off 🌿
3. Commit your changes 📝
4. PR to `experimental` ➡️ New things gather there, and every push becomes a [nightly](./downloads.md#nightly). `main` gets them once they are fit to release.

Please follow [conventional commits](https://www.conventionalcommits.org/en/v1.0.0/) for commit messages.

Before you smash that button, run what our tireless CI runs (inside `nix develop`, where all the magic lives):

```bash
treefmt
cargo nextest run --tests
# the two above and the rest: clippy, the screens of the app, the workflows
nix flake check
```

Changed how we build? CI makes nothing of its own: it builds the packages of `flake.nix`, so a new one goes into the list `release` there, and your machine builds exactly what CI does. 🧬

Green across the board? Chef's kiss. 👨‍🍳

## UI Virtuosos 🎨

Touching anything a user can see? Hold up. Our window, our terminal UI and the screens of the app (Android and the page for browsers) are one product: same actions, same words, same result. Synergy, but for real this time. 🤝

The law of the land is [`client/ui/DESIGN.md`](https://github.com/sevenautumns/niketsu/blob/main/client/ui/DESIGN.md). It is the one document around here that is not joking. Read it first. The highlights:

- Words, behaviour and what gets saved are decided once, in `niketsu-core`. The UIs just draw. 🖌️
- A new action lands in every UI in the same change. No UI left behind.
- Changed a screen of the terminal UI? Its snapshot will tell on you. Review it with `cargo insta review` and commit it. 📸
- Changed a screen of the app? Its tests run on your machine: `nix develop .#android -c gradle -p client/android :ui:jvmTest`.
- Changed what a room looks like, anywhere? This book has pictures of all three, and `nix develop .#android -c book/pictures.sh` takes them anew, on a screen nobody sees. Look at them and commit them. 🖼️

## Peer Review Paladins 👀

Your keen eye can catch what others miss. Review some [pull requests](https://github.com/sevenautumns/niketsu/pulls). 👓

## Docs Demigods 📜

Help write the gospel. Update wikis, READMEs, and inline docs. 🖋

This very book lives in `book/src`; `mdbook serve book` shows it as you write. 📖

## Community Catalysts 💬

Join the convo. Discuss, enlighten, engage. 
Currently, restricted to [Github](https://github.com/sevenautumns/niketsu).

<br>
<hr>

Let's build something legendary. Welcome to the guild. 🛡️
