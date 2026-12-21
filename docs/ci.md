# CI

Every pull request runs the same `ci.yml` jobs, with no tiers or labels,
and `check` is the one required check:

| When | What |
| --- | --- |
| every pull request | macOS fmt, clippy and workspace tests; the registry and version checks, the package list, the WASM check, the website build and lint; a release-train PR's plan |
| every push to main | the same, plus the MSRV tests on Linux. A failure here is fixed forward |
| `release.yml` | `ci.yml` once more before a release |
| Canary | push to main, nightly, or the `canary` label: `canary.yml` builds Matty's master against this tree; a failure on main opens an issue |
| Release | merging a version bump: `verify.yml`, crates.io, the showcase builds, the GitHub release, the site, then Matty's pin bump PR |

There is no merge queue: a pull request merges as soon as `check` is green
(turn on auto-merge to have it merge itself). Pull requests from this
repository run on Karya's machines, with macOS on the `karya-ci-macos`
runners (a separate `ci` user on the Mac mini); forks run on GitHub's.
Setup steps
come from the shared actions in
[karyalabs/.github](https://github.com/karyalabs/.github/tree/main/actions);
the Rust toolchain is read from `release-pins.toml`.

## Runners

gpuicn's Linux and macOS jobs can run on Karya Labs' self-hosted runners, the
same ones Matty uses.

The organization variables `KARYA_LINUX_RUNNER` and `KARYA_MACOS_RUNNER`
decide where the CI jobs run, for every Karya Labs repository. Until they
are set, the repository variables below
(<https://github.com/karyalabs/gpuicn/settings/variables/actions>) do:

| Variable | Value for the self-hosted runners | Unset |
| --- | --- | --- |
| `GPUICN_LINUX_RUNNER` | `["self-hosted","Linux","X64","matty"]` | `ubuntu-latest` |
| `GPUICN_MACOS_RUNNER` | `["self-hosted","macOS","ARM64","matty"]` | `macos-15` |

The value is a `runs-on` value written as JSON. Deleting a variable sends the
jobs back to GitHub's runners at once: do that when a machine is down, since a
job waits up to a day for an offline runner. Pull requests from forks always
get GitHub's runners, so their code never runs on these machines.

The runners must be available to this repository: register them at the
karyalabs organization level (Settings → Actions → Runners) in a runner group
that includes gpuicn, rather than on one repository.

What runs where once both are set:

| Workflow | Job | Runner |
| --- | --- | --- |
| CI | `rust` | self-hosted macOS |
| CI | `linux`, `wasm` | self-hosted Linux |
| Verify release | `registry-install` | self-hosted macOS |
| Verify release | `new-apps` | self-hosted Linux |
| Verify release | `wasm-size` | GitHub's Ubuntu 24.04 (Playwright needs that image) |
| Build release downloads | all | GitHub's runners (signing, and an arm64 Linux build) |

On a self-hosted runner the checkout keeps `target/` so builds stay warm, and
`scripts/ci/prepare-workspace` clears everything else a previous job left.
`scripts/ci/apt-install` installs GPUI's Linux libraries only when one is
missing, so the Linux runner needs them preinstalled.

## Event-driven handoff to Matty

Review and merge ordinary PRs as usual ([review-events.md](review-events.md)). For a coordinated
release, start the [release train in Matty](https://github.com/karyalabs/matty/blob/master/docs/release-pipeline.md).
Merge this support before enabling the two-repository path. Leave release
notes under `## Unreleased` and keep the exact GPUI stack compatible.

The generated release PR carries a `Matty-Base` trailer for the reviewed
consumer commit. Keep the squash message configured to include PR bodies.
PR CI (`check`) validates the generated branch, parent and tree against
the active plan. A base change requires another preview.
The ordinary compile canary still covers development. Before tagging, a
GitHub-hosted job runs Matty's first-minutes and new-message tests with a
local path dependency on the exact release candidate. It runs alongside
the existing release checks without an installation token. Failure blocks
the tag and publication.

After the crates and GitHub release are public, the Karya App sends a
`gpuicn-published` event to Matty. The message contains no version,
commands or credentials. Matty reads the approved plan and checks the tag
and registry itself. If delivery fails, rerun just that job or select
**Resume** in Matty. Never unpublish a crate to replay the handoff.

A standalone release still works. It tests the current Matty master,
then opens a draft pin PR with the registry checksum and documentation
updated. An existing branch must match exactly. A conflicting fix is
left intact for review. This path cannot authorize a Matty release.

A GPUI Kit minor bump can't pass against Matty master, which still pins
the old Kit. Push a Matty branch that pins the new Kit and patches, with
the old gpuicn release left in its lock, and merge a gpuicn commit whose
message ends with `Matty-Base: <that commit>`. Release then tests the
candidate against that commit (gpuicn 0.16.0, GPUI Kit 1.1.0).

The canary and release checks run Matty’s GPUI preparation script when present in the selected Matty checkout. The library itself continues to use stock GPUI.

If GitHub cannot assign a hosted release app builder, Recover release runner
retries that job and its dependants once on the original commit. It requires a
capacity annotation, no started steps, no other failed job and unchanged main.
It never retries crate publication or a user cancellation.
