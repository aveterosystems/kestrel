# Making a release

1. In a pull request, set the new version in `Cargo.toml` (`0.1.0-alpha.2` for an alpha), run `cargo update --workspace`, bring `packaging/release-notes.md` up to date, and merge it.
2. Read the titles of the pull requests merged since the last release: GitHub lists them under "What's Changed". Rename any that aren't clear on their own, as [AGENTS.md](../AGENTS.md#pull-request-titles) says.
3. Wait until the checks have passed on `main`. The Mac may be missing there: GitHub often has none free.
4. Tag that commit:

   ```sh
   git fetch origin
   git tag v0.1.0-alpha.1 origin/main
   git push origin v0.1.0-alpha.1
   ```

The [release workflow](../.github/workflows/release.yml) then builds the program for macOS, Windows and Linux, starts each one from its package, and publishes the release. It stops if the tag is not the version in `Cargo.toml`, is not on `main`, or has not passed the checks there.

## When GitHub has no Mac

GitHub gives up after about 15 minutes. The release then stays a draft with the other two systems in it. On a Mac with an Apple processor and `gh` signed in, run:

```sh
scripts/release-mac.sh v0.1.0-alpha.1
```

It builds the tag in a folder of its own, starts the program, adds it to the draft and publishes the release. Keep the Mac unlocked until it is done, as the window has to draw.

## Trying a build first

Give a pull request the label `preview`, or run the workflow by hand from the Actions page. The packages are at the bottom of the page of the run for 14 days, and nothing is published. A later push to the pull request builds nothing: take the label off and put it on again.

To do the same for the system you are on, run `scripts/package.sh` and `scripts/launch-check.sh`.

## If a release is bad

Make a new version. Never move a tag or replace a file that people may have.

## What is not there yet

- **Signing.** Neither macOS nor Windows knows who made the program, so both warn when it is opened the first time. It needs an Apple developer account and a certificate for Windows.
- **Installing updates.** The program says when a newer release is out and opens its page. It doesn't download or install it, which needs signed packages first.
- **Macs with an Intel processor, and Windows and Linux on Arm.** They have to build it themselves.
