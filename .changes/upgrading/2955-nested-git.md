### Files under a nested `.git` are no longer read into a bundle

**This affects a corpus that holds a git repository of its own**, such as a clone at `.yidam/roles`.
Files under a nested `.git` are no longer read into a bundle or counted in a role's hash.
Before, they were read as the corpus's files, which made the bundle larger. A build could also fail
when git removed a file during it. A submodule's `.git` file is left out too.

A bundle of such a corpus is smaller when it is next built, so its digest changes.
No hash in a `tonpa.lock` changes, and an installed dependency still matches its pin.

**What to do.** Build the bundle again with `yidam bundle`. A corpus with no repository inside it is
not affected.
