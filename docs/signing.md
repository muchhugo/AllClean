Português: [signing.pt-BR.md](signing.pt-BR.md)

# Signing releases with minisign

AllClean has no paid Apple or Windows certificate. Instead, every release can carry
[minisign](https://jedisct1.github.io/minisign/) signatures: a free key pair that only the
maintainer holds, so anyone can check that a file came from the project and wasn't changed.

The release job in `.github/workflows/build.yml` signs `SHA256SUMS.txt` with
`scripts/sign-release.sh`. It holds every installer's checksum, so that one signature
covers them all. It does this when the repository has the secret `MINISIGN_SECRET_KEY`.
Without it, the job publishes the release unsigned and leaves a notice in the run. The
`signing` job also signs a test file on every push to main and on manual runs, so a
missing or wrong secret shows up before a release needs it.

The project key is a minisign 2 key (SLH-DSA, post-quantum). Its public key starts with
`U0`, and its signatures are `.minisig2` files. Checking them needs minisign 2.0 or newer;
minisign 0.12 and earlier can't. CI downloads minisign 2.0.1 from its GitHub release and
checks the file against a SHA-256 written in the script.

## One-time setup (on the Mac)

1. Install minisign 2.0 or newer (`minisign -v` shows the version):

   ```bash
   brew install minisign
   ```

2. Create the key pair. It asks for a password: pick a long one and keep it in your
   password manager.

   ```bash
   mkdir -p ~/.minisign && chmod 700 ~/.minisign
   minisign -G -p ~/.minisign/allclean.pub -s ~/.minisign/allclean.key
   ```

   `allclean.key` is the secret key. Never commit it, never paste it in an issue or a
   chat, and keep a backup somewhere safe (an encrypted disk or your password manager).
   If it is lost, releases can't be signed with the same key again.

3. Put the public key in the READMEs. Print it:

   ```bash
   cat ~/.minisign/allclean.pub
   ```

   The second line (it starts with `U0`) is the public key. Put it after `-P` in the
   verify command of `README.md` and `README.pt-BR.md`. The public key is not a secret.
   The signing script reads it from `README.md` and stops if the secret key doesn't match.

4. Add the secrets to GitHub, in the repository's **Settings › Secrets and variables ›
   Actions › New repository secret**:

   - `MINISIGN_SECRET_KEY`: the whole content of `~/.minisign/allclean.key`, both lines.
     `pbcopy < ~/.minisign/allclean.key` copies it.
   - `MINISIGN_PASSWORD`: the password from step 2.

   Or, with the GitHub CLI, from the repository folder:

   ```bash
   gh secret set MINISIGN_SECRET_KEY < ~/.minisign/allclean.key
   gh secret set MINISIGN_PASSWORD
   ```

   The second command asks for the password, so it doesn't end up in your shell history.

## On each release

Nothing to do. The release job writes the key to a private temporary file, checks that it
matches the public key in `README.md`, signs, checks every signature against that public key
and deletes the file. If the keys don't match, the job stops before publishing anything.

To check a published release yourself, in a folder with all of its files:

```bash
minisign -Vm SHA256SUMS.txt -p ~/.minisign/allclean.pub
shasum -a 256 -c SHA256SUMS.txt
```

## If the key leaks or is lost

Make a new pair (step 2), update both READMEs and the two secrets, and say in the next
release notes that the key changed and why. Old releases stay signed with the old key.
