# Nightlies and releases

## The nightly

Kestrel Nightly is a second app beside Kestrel, with a yellow icon, a name and settings of its own. Whoever tries what was merged runs it, so problems are found before a release.

- **One comes out about every six hours**, with all that was merged since the last. There is none if only documents changed. The [nightly workflow](../.github/workflows/nightly.yml) builds and starts it on each system and publishes it as a pre-release.
- **To have one at once**, open that workflow on the Actions page and choose **Run workflow**. Do it before merging something risky, and that change won't share a nightly with the ones before it.
- **It updates itself.** It asks GitHub at the start and every hour, downloads the next one, checks it against GitHub's checksum and becomes it when it quits or on **Restart to update**. This can be switched off in About.
- **Its version** is that of the coming release, the day and the number of the run, such as `0.1.0-nightly.20261228.57`. The tag is `nightly-v…`, as the program of a release takes every `v…` for a release.
- **About says which one you have**: its version, the newest change in it and the commit, which opens on GitHub.
- **You can go back.** Choose **Use another nightly** in About and pick one from the list. Going to an older one switches **Update automatically** off, so that it stays. Switch it on again, or pick the top one, to go on.
- **The downloads of the 20 newest are kept**, which is about five days, and the tags of all.
- **If GitHub has no Mac free**, that nightly comes out without a package for macOS. Another [workflow](../.github/workflows/nightly-mac.yml) then tries up to six times to add it to the newest one, and Macs update then. If it is still missing, run that workflow by hand from the Actions page.
- **The tests on `main` run at the same time**, and a nightly doesn't wait for them. They have passed on the pull request, and the nightly has started on that system.

## Making a release

**A release is a nightly that has been used and found good**, built again under its own name. It isn't the newest state of `main`, so what was merged since can't break it.

1. **Use the nightly.** About says which one you have and the newest change in it.
2. **Choose the last pull request that should be in.** The release has everything up to there, and the rest of the nightly it came out in. If the newest nightly has a problem, choose one from the nightly before it, or fix it on `main` and use the next nightly first.
3. **Put the label `release candidate` on it.** Open the merged pull request on GitHub, choose **Labels** on the right, and pick it. Choose another later and its draft replaces this one. It can't be one from a fork, or from before the label existed: take the next one then. Nor can it be one from a nightly older than the last change to `.github/workflows` on `main`, as GitHub lets no workflow make a release of that: take one from a newer nightly.
4. **Wait for the comment** on that pull request, within an hour. It links to the draft of the release, or says why there is none.
5. **Read the draft.** GitHub lists the titles of all pull requests since the last release under "What's Changed". Choose **Edit** to change any that aren't clear on their own, as [AGENTS.md](../AGENTS.md#pull-request-titles) says. Try the packages at the bottom of the draft if you like.
6. **Choose Publish release.** Until then nobody else can see it.

The [release workflow](../.github/workflows/release.yml) takes the first nightly that has the pull request. The release has all that is in that nightly, also what was merged after the pull request: the comment names the nightly, and its page on GitHub lists what is new in it. It stops if there is none yet. It runs all tests on that commit for Windows and Linux while it builds, and makes no draft if one fails.

**The version** comes from `Cargo.toml`, which holds the version `main` is on its way to. While that is an alpha, such as `0.1.0-alpha.1`, each release takes the next free number. For 0.1.0 itself, set `0.1.0` there in a pull request, and choose that one or a later one. After it is out, set the next one, such as `0.2.0-alpha.1`.

## When GitHub has no Mac

GitHub gives up after about 15 minutes, and the comment says that macOS is missing from the draft. Run the failed job again from the Actions page. Or on a Mac with an Apple processor and `gh` signed in, run what the comment says:

```sh
scripts/release-mac.sh v0.1.0-alpha.2
```

It builds the same commit in a folder of its own, starts the program and adds it to the draft. Keep the Mac unlocked until it is done, as the window has to draw.

## Trying a pull request before it's merged

Most changes can be tried in the nightly after they're merged. For a risky one, put the label `preview` on the open pull request. The packages are at the bottom of the page of the [Preview](../.github/workflows/preview.yml) run for 14 days, and nothing is published. A later push builds nothing: take the label off and put it on again.

To do the same for the system you are on, run `scripts/package.sh` and `scripts/launch-check.sh`.

## The labels

| Label | Put it on | What happens |
|---|---|---|
| `preview` | an open pull request | Builds it for all systems, to download and try |
| `release candidate` | a merged pull request | Makes the draft of a release from the nightly it came out in |

GitHub's own labels, such as `bug` and `enhancement`, are for sorting only. Nothing here acts on them.

## If a release is bad

Make a new version. Never move a tag or replace a file that people may have.

## What is not there yet

- **Signing.** Neither macOS nor Windows knows who made the program, so both warn when it is opened the first time. It needs an Apple developer account and a certificate for Windows.
- **Installing updates of a release.** The program says when a newer release is out and opens its page. Only a nightly installs updates, and it trusts GitHub for them. For everyone else that needs signed packages first.
- **Macs with an Intel processor, and Windows and Linux on Arm.** They have to build it themselves.
