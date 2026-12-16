# Reviewing contributions

On the repository page, choose **Watch → Custom → Pull requests** for new
contributions. Use **Subscribe** on individual PRs to follow replies, review
updates and pushes. GitHub delivers those events according to your notification
settings. The queue workflow never polls, pings contributors or posts comments.

1. Review the changes and check the latest commit. For a fork, separately
   approve running CI only when safe. The queue command cannot approve CI.
2. Submit an **Approve** review on that commit. In the PR conversation, add a
   new top-level comment containing only `/queue FULL_SHA`. Replace `FULL_SHA`
   with the full 40-character lowercase SHA from the Commits tab. The reviewer
   needs write access. Administrators may request their own PRs with the same
   explicit command because GitHub disallows self-review.
3. Check **Actions → Review queue** for the run summary and the PR for
   GitHub's queue status. A ready head enters the merge queue. A contributor
   fork without write access can wait for required checks via native auto-merge.
   For a branch in this repository, a request made before checks pass is
   reconsidered when PR CI succeeds on that exact SHA, including a successful
   retry. For a fork owned by a maintainer, request after checks pass.
   After a push, review the new commit and use a new comment.

To cancel a pending request before enrollment, delete the command or edit
it. If you made several requests for the same head, cancel each one. Edits
cannot create a request. Closing, reopening, retargeting, converting to draft,
force-pushing, dismissing a review or removing a PR from the queue requires
a fresh command. A later CI retry cannot revive a consumed request. The
workflow examines the last 100 relevant timeline entries. If the request
falls outside that window, make a new one.

Only ready PRs into the default branch qualify. A maintainer's outstanding
request for changes blocks enrollment. Release manifests, dependency pins,
scripts and GitHub automation go through manual review and queueing.

The SHA and review are checked at enrollment. GitHub owns subsequent queue
and auto-merge decisions. Remove the PR from the queue or disable auto-merge
before withdrawing approval or pushing with write access. This workflow
doesn't set branch rules or continuously enforce reviews.

## Execution boundary

GitHub loads the default-branch workflow for `issue_comment` and
`workflow_run`. The completion path only considers a successful run of
`.github/workflows/ci.yml` linked to one same-repository pull request.
The job runs on a GitHub-hosted runner without a checkout, caches or
artifacts. The read-only preflight checks the live command, review, current
permissions and PR metadata. The job repeats the checks against the same
comment ID before enrollment.
The pinned GitHub App token action uses the existing Karya app credentials
to issue a short-lived token for this repository alone with Contents and Pull
requests write access. GitHub requires write access for merge operations.
An app installation token lets queue and push events trigger normal downstream
CI. The only mutations are native queue or auto-merge enrollment with
`expectedHeadOid`. The workflow has no tag, release, downstream pin update,
workflow dispatch, merge bypass or direct push steps.
