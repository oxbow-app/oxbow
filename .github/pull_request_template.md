<!--
Thanks for sending a change! A few things first:

- Give the pull request a Conventional Commits title, such as `fix(grid): keep the selection after a refresh`. It
  becomes the title of the commit on `main`.
- For anything bigger than a small fix, open an issue before writing the code, so we agree on the approach and
  your time is not wasted.
- Contributions are made under the MIT License, with nothing to sign. CONTRIBUTING.md says why ("License").
- Security fixes go through private reporting (SECURITY.md), not a public pull request.
-->

## Checklist

- [ ] There is an issue for this change, or it is a small fix: Fixes #
- [ ] The title of this pull request follows Conventional Commits (CONTRIBUTING.md, "Commit titles")
- [ ] I ran the checks for the side I changed: `npx ng build` and `npx ng test --watch=false`, or `cargo fmt`,
      `cargo clippy` and `cargo test` in `src-tauri/`
- [ ] Tests cover the change
- [ ] I wrote this change, or say below where it comes from, and I contribute it under the MIT License
- [ ] Driver changes pass the integration tests (`cargo test --all-features -- --ignored`, with Docker running)
- [ ] I tried it in the running app (`npm run tauri dev`)

## Kind of change

- [ ] Bug fix
- [ ] Feature
- [ ] Refactor (no change in behavior)
- [ ] Performance
- [ ] Tests
- [ ] Docs, skills or agent instructions
- [ ] Build or dependencies

## What happens today

<!-- The current behavior, or the problem this solves. -->

## What happens with this change

<!-- What someone using Oxbow (or working on its code) gets from it. -->

## Breaking change

- [ ] No
- [ ] Yes: it changes a stored file format or the app identifier (describe below what happens to existing data)

## Screenshots and notes

<!-- Before and after for UI changes; anything a reviewer should know. -->
