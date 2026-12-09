# Contribute

niketsu is developed on [GitHub](https://github.com/sevenautumns/niketsu).

## Report a bug

Open a [bug report](https://github.com/sevenautumns/niketsu/issues/new).
Say what you did, what you expected and what happened instead. What niketsu
wrote in the chat helps, and so does its log; `--log-level-chat debug` shows
more of it.

## Ask for a feature

Open a [feature request](https://github.com/sevenautumns/niketsu/issues/new).

## Change the code

niketsu is written in Rust. [Building](./building.md) says how to build it.

```bash
git clone https://github.com/sevenautumns/niketsu.git
cd niketsu
```

1. Fork the repository.
2. Make a branch for your change.
3. Commit it. Commit messages follow
   [conventional commits](https://www.conventionalcommits.org/en/v1.0.0/).
4. Open a pull request to `main`.

Before you open it, run what the checks run, inside `nix develop`:

```bash
cargo nextest run
treefmt
nix flake check
```

### Changes to what a user sees

niketsu has a window and a terminal UI, and they are one product: the same
actions, in the same words, with the same result. The rules for that are in
[`client/ui/DESIGN.md`](https://github.com/sevenautumns/niketsu/blob/main/client/ui/DESIGN.md).
Read it before you add or change anything a user can see. In short:

- A word, what an action does and what gets saved are decided once, in
  `niketsu-core`. The two UIs only draw it and bind input to it.
- A new action is answered in both UIs in the same change.
- A changed screen of the terminal UI changes its snapshot. Look at the
  difference with `cargo insta review` and commit it.

## Review

Reading a [pull request](https://github.com/sevenautumns/niketsu/pulls) and
saying what you see is a contribution too.

## Documentation

This book is in `book/src`. `mdbook serve book` shows it as you write.
