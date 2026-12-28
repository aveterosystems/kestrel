# Nightlies and releases

## The nightly

Kestrel Nightly is a second app beside Kestrel, with a yellow icon, a name and settings of its own. Whoever tries what was merged runs it, so problems are found before a release.

- **Every merge into `main` makes one**, except one that only changes documents. The [nightly workflow](../.github/workflows/nightly.yml) builds and starts it on each system and publishes it as a pre-release. If more is merged meanwhile, the next one has all of it.
- **It updates itself.** It asks GitHub at the start and every hour, downloads the next one, checks it against GitHub's checksum and becomes it when it quits or on **Restart to update**. This can be switched off in About.
- **Its version** is that of the coming release, the day and the number of the run, such as `0.1.0-nightly.20261228.57`. The tag is `nightly-v…`, as the program of a release takes every `v…` for a release.
- **About says which one you have**: its version, the newest change in it and the commit, which opens on GitHub.
- **You can go back.** Choose **Use another nightly** in About and pick one from the list. Going to an older one switches **Update automatically** off, so that it stays. Switch it on again, or pick the top one, to go on.
- **The downloads of the 20 newest are kept**, and the tags of all.
- **If GitHub has no Mac free**, that nightly has no package for macOS, and Macs wait for the next. To build one again, run the workflow by hand from the Actions page.
- **The tests on `main` run at the same time**, and a nightly doesn't wait for them. They have passed on the pull request, and the nightly has started on that system.

## Making a release

**A release is a nightly that has been used and found good**, built again under its own name. It isn't the newest state of `main`, so what was merged since can't break it.

1. Use the nightly for a while. About says which one you have.
2. Pick the one to release. If the newest has a problem, take the last one without it, or fix the problem on `main` and use the next nightly first.
3. Read the titles of the pull requests merged since the last release: GitHub lists them under "What's Changed". Rename any that aren't clear on their own, as [AGENTS.md](../AGENTS.md#pull-request-titles) says. `packaging/release-notes.md` is taken as it was in that nightly, so bring it up to date before.
4. Tag that nightly with the version of the release:

   ```sh
   git fetch origin --tags
   git tag v0.1.0-alpha.2 nightly-v0.1.0-nightly.20261228.57
   git push origin v0.1.0-alpha.2
   ```

The [release workflow](../.github/workflows/release.yml) then builds that commit for macOS, Windows and Linux, starts each one from its package, and publishes the release. It stops if the commit was never a nightly, isn't on `main`, or hasn't passed the checks there.

`Cargo.toml` holds the version that `main` is on its way to. An alpha of it needs no change there. After the release itself, such as 0.1.0, set the next one in a pull request.

## When GitHub has no Mac

GitHub gives up after about 15 minutes. The release then stays a draft with the other two systems in it. On a Mac with an Apple processor and `gh` signed in, run:

```sh
scripts/release-mac.sh v0.1.0-alpha.2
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
