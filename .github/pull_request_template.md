## What changes, and why

<!-- Delete everything below unless this touches `client/ui` or `client/core/src/ui`. -->

## UI checklist

The rules are in `client/ui/DESIGN.md`; this is its §10. Tick a line, or say
under it why it does not apply.

- [ ] **Motivation:** every border, colour and marker shows state or structure
- [ ] **Words:** no user-visible literal in `client/ui`; every word is in §4
- [ ] **Parity:** the `Action` is answered in both UIs; §3 is up to date
- [ ] **Exception:** the normal state shows no badge
- [ ] **Signal:** no meaning carried by colour alone
- [ ] **Tokens:** no literal colour in a view; no numeric literal in a view of
      iced; no size of a TUI overlay outside `widget/size.rs`
- [ ] **Saving:** no UI writes `config.toml`; nothing asks the user to save
- [ ] **Discoverable:** the action shows in the footer/help or as a control
- [ ] **Snapshots:** the TUI's screen snapshots are updated and their diff is
      looked at (`cargo insta review`); iced changes come with screenshots
