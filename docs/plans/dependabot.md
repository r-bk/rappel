# Dependabot for the crates

Status: in progress.

## Why

Dependabot moves the pinned actions since `docs/plans/ci.md`. The crates
that the manifests name still move only when someone moves them by hand.
The maintainer asked for Dependabot to move them too.

## What

1. **`github: configure Dependabot for the crates`.** A weekly pull
   request moves the crates that the manifests name to their newest
   compatible releases, in both lock files, and each breaking release
   gets a pull request of its own.

The step is a commit after this plan, in the same pull request.

## Decisions and their reasons

| Decision                                                                | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Keep the default strategy of Dependabot for Cargo                       | It raises a requirement of a `Cargo.toml` only when the requirement does not allow the new release, so a compatible release moves `Cargo.lock` alone (`requirements_update_strategy` in [update_checker.rb](https://github.com/dependabot/dependabot-core/blob/main/cargo/lib/dependabot/cargo/update_checker.rb))                                                                                                                                                                                                                                                  |
| Leave the indirect crates to the security updates and to `cargo update` | Chosen by the maintainer. Version updates take only the crates that a manifest names, and security updates still move any crate of a lock file that has a vulnerability ([allow](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-options-reference#allow--)). A release of an indirect crate can change rappel while every test passes, as polling 3.12.0 did through calloop ([smol-rs/polling#284](https://github.com/smol-rs/polling/issues/284)), so it moves when someone runs `cargo update` and can measure what changes |
| Group the minor and patch releases in one weekly pull request           | They are compatible, so the group builds without changes to the code. Dependabot applies Cargo's rules to versions below 1.0, so 0.14 to 0.15 counts as a major release and stays out (`update_type` in [version.rb](https://github.com/dependabot/dependabot-core/blob/main/cargo/lib/dependabot/cargo/version.rb))                                                                                                                                                                                                                                                |
| Give each breaking release a pull request of its own                    | It may need changes to the code. `group-by: dependency-name` puts the change of one crate in every directory into one pull request ([group-by](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-options-reference#group-by-groups))                                                                                                                                                                                                                                                                                              |
| Update the lock file of the fuzz crate with the one of the workspace    | The check fails when the fuzz crate locks a dependency of `rappel-vt` at another version than `Cargo.lock` (`AGENTS.md`, Commands)                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Ignore polling                                                          | It is pinned at 3.11.0, since 3.12.0 wakes rappel after each frame ([smol-rs/polling#284](https://github.com/smol-rs/polling/issues/284)). The ignore goes once a release holds the fix of [smol-rs/polling#285](https://github.com/smol-rs/polling/pull/285)                                                                                                                                                                                                                                                                                                       |
| Keep moving the toolchain pin by hand                                   | Chosen by the maintainer. Dependabot changes `rust-toolchain.toml` alone (`fetch_files` in [file_fetcher.rb](https://github.com/dependabot/dependabot-core/blob/main/rust_toolchain/lib/dependabot/rust_toolchain/file_fetcher.rb)), while the workspace keeps `rust-version` of `Cargo.toml` equal to the pin (dad77b28ca)                                                                                                                                                                                                                                         |
| Prefix the commits with `[dependabot]`                                  | As for the actions (`docs/plans/ci.md`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |

## Hidden behaviour changes

None for those who use rappel.

## Limits

- Whether one pull request moves both lock files shows on the first run
  after the merge, since Dependabot reads its configuration from `main`.
  A pull request that moves one of them fails the check of the fuzz lock.
- Dependabot sorts a crate by its newest release. A crate with a breaking
  release waiting therefore leaves the weekly group, and its compatible
  releases come only with the breaking one, in its pull request
  (`allow_grouping?` in
  [semver_grouping_rules.rb](https://github.com/dependabot/dependabot-core/blob/main/updater/lib/dependabot/updater/semver_grouping_rules.rb)).
- Dependabot waits 3 days after a release before it proposes it
  ([cooldown](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-options-reference#cooldown-)).

## Progress

| Step                                           | State   |
| ---------------------------------------------- | ------- |
| 1. github: configure Dependabot for the crates | done    |
