# Move the publish secrets to the `release` environment

2026-12-14

`CARGO_REGISTRY_TOKEN`, `AUR_SSH_KEY`, `BREW_SSH_KEY` and `SCOOP_SSH_KEY` are
org secrets, and the jobs of `ci.yml` that read them already run in the
`release` environment. The environment deploys only `v*` tags and holds no
secret (checked 2026-12-23). The owner decided to move them, and holds the
values:

```sh
gh secret set <NAME> --env release -R kryptic-sh/pikr
```

Then check that the next release publishes with them, and drop the "org secrets
today" comments in `ci.yml`. Deleting or narrowing the org copies afterwards is
a separate step that needs the owner's go-ahead; kryptic-sh/actions tracks it
for every repository.
