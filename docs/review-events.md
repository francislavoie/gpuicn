# Reviewing contributions

On the repository page, choose **Watch → Custom → Pull requests** for new
contributions. Use **Subscribe** on individual PRs to follow replies, review
updates and pushes.

1. For a pull request from a fork, GitHub holds its CI until a maintainer
   approves the run (**Approve and run workflows** on the PR). Read any change
   under `.github/` first: a fork runs its own copy of the workflows.
2. Review the change. `check` must be green ([ci.md](ci.md)).
3. Turn on auto-merge (**Enable auto-merge**, squash) or merge directly.
   GitHub squashes it onto main once `check` passes. There is no queue and
   no `/queue` command any more.
4. CI runs again on main. Fix a failure there before merging more.
