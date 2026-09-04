# Releasing ToolSeal

## 1. Validate

```bash
./scripts/release-check.sh
```

The gate runs tests, formatting, clippy, `cargo package`, an isolated `cargo install`, and the expected pass/fail capability-drift demo.

## 2. Update release notes

Move relevant `CHANGELOG.md` entries into the release section and update `RELEASE_NOTES_v0.1.0.md` for the tagged version.

## 3. Tag

After the public repository is clean and CI is green:

```bash
git tag -a v0.1.0 -m "ToolSeal v0.1.0"
git push origin v0.1.0
```

The tag triggers `.github/workflows/release.yml`, which builds platform binaries and creates the GitHub release.

## 4. Verify the release

From a clean machine or temporary directory:

```bash
cargo install --git https://github.com/tuan908/toolseal --tag v0.1.0
toolseal --version
```

Then run the README quickstart before announcing the release.
