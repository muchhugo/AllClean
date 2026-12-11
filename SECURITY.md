Português: [SECURITY.pt-BR.md](SECURITY.pt-BR.md)

# Security

AllClean moves files to the Trash, so a flaw that makes it touch something outside the places it cleans is taken seriously.

## Supported versions

Only the latest version gets fixes. Update from the [latest release](https://github.com/muchhugo/AllClean/releases/latest).

## How to report

Don't post the details in a public issue. Open an [issue](https://github.com/muchhugo/AllClean/issues/new) saying only that you found a security problem and on which system (macOS, Windows or Linux), and we'll agree on a private way to talk.

It helps a lot to know:

- the AllClean version and the system version;
- what happens and what should happen;
- the steps to reproduce it, ideally with test folders rather than your real files.

## What counts as a security problem

- AllClean moving something the guard (`engine/src/guard.rs`) should refuse, such as SSH or GPG keys, saved passwords, mail, synced folders or anything on **Never delete**.
- A crafted path (symlink, Windows junction, odd name) that makes an item leave the places AllClean cleans.
- The app downloading or running anything on its own. It only reads the newest version number from GitHub.
- An installer asking for more permission than it needs.
