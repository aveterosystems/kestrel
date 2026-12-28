# Nightlies and releases

## The nightly

Kestrel Nightly is a second app beside Kestrel, with a yellow icon, a name and settings of its own. Whoever tries what was merged runs it, so problems are found before a release.

- **Every merge into `main` makes one**, except one that only changes documents. The [nightly workflow](../.github/workflows/nightly.yml) builds and starts it on each system and publishes it as a pre-release. If more is merged meanwhile, the next one has all of it.
- **It updates itself.** It asks GitHub at the start and every hour, downloads the next one, checks it against GitHub's checksum and becomes it when it quits or on **Restart to update**. This can be switched off in About.
- **Its version** is that of the coming release, the day and the number of the run, such as `0.1.0-nightly.20261228.57`. The tag is `nightly-v…`, as the program of a release takes every `v…` for a release.
- **The ten newest are kept.** To go back, download an older one and switch off **Update automatically**.
- **If GitHub has no Mac free**, that nightly has no package for macOS, and Macs wait for the next. To build one again, run the workflow by hand from the Actions page.
- **The tests on `main` run at the same time**, and a nightly doesn't wait for them. They have passed on the pull request, and the nightly has started on that system.

## Making a release

Release what has been used as a nightly for a while.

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

## Trying a pull request before it's merged

Most changes can be tried in the nightly after they're merged. For a risky one, give the pull request the label `preview`, or run the workflow by hand from the Actions page. The packages are at the bottom of the page of the run for 14 days, and nothing is published. A later push to the pull request builds nothing: take the label off and put it on again.

To do the same for the system you are on, run `scripts/package.sh` and `scripts/launch-check.sh`.

## If a release is bad

Make a new version. Never move a tag or replace a file that people may have.

## What is not there yet

- **Signing.** Neither macOS nor Windows knows who made the program, so both warn when it is opened the first time. It needs an Apple developer account and a certificate for Windows.
- **Installing updates of a release.** The program says when a newer release is out and opens its page. Only a nightly installs updates, and it trusts GitHub for them. For everyone else that needs signed packages first.
- **Macs with an Intel processor, and Windows and Linux on Arm.** They have to build it themselves.
